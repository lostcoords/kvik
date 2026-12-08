//! The module names that a JavaScript module imports, for `kvik compile`.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression, ImportAttributeKey,
    ImportDeclaration, ImportExpression, ObjectExpression, ObjectPropertyKind, PropertyKey, WithClause,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;

/// How a dependency is referenced by its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    /// A static import or re-export.
    Import,
    /// A dynamic import, which may be caught when its target is unavailable.
    Dynamic,
    /// A CommonJS require.
    Require,
    /// A CommonJS resolution without loading the target.
    Resolve,
}

/// One import of a module: the name as the source wrote it, and its attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The name, such as `./a.json`.
    pub name: String,
    /// Each attribute, a key and a value, such as `("type", "json")`, in the order of the source.
    pub attributes: Vec<(String, String)>,
    /// The resolution and loading operation.
    pub kind: ImportKind,
}

/// The dependencies of JavaScript in source order: static imports and re-exports, literal dynamic imports, and
/// literal `require`, `require.resolve`, or `module.require` calls. `commonjs` selects script parsing. Import
/// attributes come from literal `with` options; computed module names are not followed.
///
/// # Errors
///
/// Returns the first syntax error for the selected module format.
pub fn imports(javascript: &str, commonjs: bool) -> Result<Vec<Import>, String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(
        &allocator,
        javascript,
        if commonjs { SourceType::cjs() } else { SourceType::mjs() },
    )
    .parse();
    if let Some(error) = parsed.diagnostics.errors().next() {
        return Err(error.message.to_string());
    }
    let mut finder = Finder { imports: Vec::new() };
    finder.visit_program(&parsed.program);
    Ok(finder.imports)
}

/// Collects the imports of a program.
struct Finder {
    imports: Vec<Import>,
}

impl Finder {
    fn add(&mut self, name: &str, attributes: Vec<(String, String)>, kind: ImportKind) {
        let import = Import {
            name: name.to_owned(),
            attributes,
            kind,
        };
        if !self.imports.contains(&import) {
            self.imports.push(import);
        }
    }
}

/// The attributes of a `with` clause.
fn clause_attributes(clause: Option<&WithClause<'_>>) -> Vec<(String, String)> {
    let Some(clause) = clause else {
        return Vec::new();
    };
    clause
        .with_entries
        .iter()
        .map(|entry| {
            let key = match &entry.key {
                ImportAttributeKey::Identifier(identifier) => identifier.name.as_str(),
                ImportAttributeKey::StringLiteral(literal) => literal.value.as_str(),
            };
            (key.to_owned(), entry.value.value.to_string())
        })
        .collect()
}

/// The name of a key of an object literal.
fn key_name<'a>(key: &PropertyKey<'a>) -> Option<&'a str> {
    match key {
        PropertyKey::StaticIdentifier(name) => Some(name.name.as_str()),
        PropertyKey::StringLiteral(name) => Some(name.value.as_str()),
        _ => None,
    }
}

/// Each property of the object literal `object` with a string literal as its value.
fn literal_properties<'o, 'a>(object: &'o ObjectExpression<'a>) -> impl Iterator<Item = (&'a str, &'o Expression<'a>)> {
    object.properties.iter().filter_map(|property| match property {
        ObjectPropertyKind::ObjectProperty(property) => Some((key_name(&property.key)?, &property.value)),
        ObjectPropertyKind::SpreadProperty(_) => None,
    })
}

/// The attributes of the options of an `import()`: the string literals of `{ with: { ... } }`.
fn options_attributes(options: Option<&Expression<'_>>) -> Vec<(String, String)> {
    let Some(Expression::ObjectExpression(options)) = options else {
        return Vec::new();
    };
    let with = literal_properties(options).find_map(|(key, value)| match value {
        Expression::ObjectExpression(with) if key == "with" => Some(with),
        _ => None,
    });
    let Some(with) = with else {
        return Vec::new();
    };
    literal_properties(with)
        .filter_map(|(key, value)| match value {
            Expression::StringLiteral(value) => Some((key.to_owned(), value.value.to_string())),
            _ => None,
        })
        .collect()
}

impl<'a> Visit<'a> for Finder {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        let callee = call.callee.without_parentheses();
        let kind = if callee.is_specific_member_access("require", "resolve") {
            Some(ImportKind::Resolve)
        } else if callee.is_specific_id("require") || callee.is_specific_member_access("module", "require") {
            Some(ImportKind::Require)
        } else {
            None
        };
        if let Some(kind) = kind {
            let name = match call.arguments.as_slice() {
                [Argument::StringLiteral(name)] => Some(name.value.as_str()),
                [Argument::TemplateLiteral(template)] if template.expressions.is_empty() => template
                    .quasis
                    .first()
                    .and_then(|quasi| quasi.value.cooked.as_ref())
                    .map(AsRef::as_ref),
                _ => None,
            };
            if let Some(name) = name {
                self.add(name, Vec::new(), kind);
            }
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_import_declaration(&mut self, declaration: &ImportDeclaration<'a>) {
        self.add(
            &declaration.source.value,
            clause_attributes(declaration.with_clause.as_deref()),
            ImportKind::Import,
        );
    }

    fn visit_export_from_declaration(&mut self, declaration: &ExportFromDeclaration<'a>) {
        self.add(
            &declaration.source.value,
            clause_attributes(declaration.with_clause.as_deref()),
            ImportKind::Import,
        );
    }

    fn visit_export_all_declaration(&mut self, declaration: &ExportAllDeclaration<'a>) {
        self.add(
            &declaration.source.value,
            clause_attributes(declaration.with_clause.as_deref()),
            ImportKind::Import,
        );
    }

    fn visit_import_expression(&mut self, expression: &ImportExpression<'a>) {
        let attributes = options_attributes(expression.options.as_ref());
        match &expression.source {
            Expression::StringLiteral(literal) => self.add(&literal.value, attributes, ImportKind::Dynamic),
            Expression::TemplateLiteral(template) if template.expressions.is_empty() => {
                if let Some(cooked) = template.quasis.first().and_then(|quasi| quasi.value.cooked.as_ref()) {
                    self.add(cooked, attributes, ImportKind::Dynamic);
                }
            }
            _ => {}
        }
        walk::walk_import_expression(self, expression);
    }
}

#[cfg(test)]
mod tests {
    use super::{Import, ImportKind, imports};

    /// The name and the attributes of each import of `source`, as text.
    fn found(source: &str) -> Vec<String> {
        imports(source, false)
            .unwrap()
            .into_iter()
            .map(|Import { name, attributes, .. }| format!("{name} {attributes:?}"))
            .collect()
    }

    #[test]
    fn each_static_and_literal_import_is_found_once_in_order() {
        let source = r#"
            import a from "./a.ts";
            import "./side.js";
            export { b } from "./b.ts";
            export * from "./c.ts";
            export * as d from "./d.ts";
            import fs from "node:fs";
            const e = await import("./e.ts");
            const f = await import(`./f.ts`);
            const g = await import(`./${name}.ts`);
            const h = await import(name);
            import again from "./a.ts";
            export const local = 1;
        "#;

        let names: Vec<String> = imports(source, false)
            .unwrap()
            .into_iter()
            .map(|import| import.name)
            .collect();
        assert_eq!(
            names,
            [
                "./a.ts",
                "./side.js",
                "./b.ts",
                "./c.ts",
                "./d.ts",
                "node:fs",
                "./e.ts",
                "./f.ts"
            ]
        );
    }

    #[test]
    fn each_import_keeps_its_attributes_and_one_name_with_two_types_is_two_imports() {
        let source = r#"
            import data from "./a.json" with { type: "json" };
            import text from "./a.json" with { "type": "text" };
            import code from "./a.json";
            export { x } from "./b.txt" with { type: "text" };
            export * from "./c.json" with { type: "json" };
            const d = await import("./d.md", { with: { type: "text", "mode": "x", n: 1 }, other: 2 });
            const e = await import("./e.json", options);
            import again from "./a.json" with { type: "json" };
        "#;
        assert_eq!(
            found(source),
            [
                r#"./a.json [("type", "json")]"#,
                r#"./a.json [("type", "text")]"#,
                "./a.json []",
                r#"./b.txt [("type", "text")]"#,
                r#"./c.json [("type", "json")]"#,
                r#"./d.md [("type", "text"), ("mode", "x")]"#,
                "./e.json []",
            ]
        );
    }

    #[test]
    fn imports_and_requires_keep_distinct_resolution_kinds() {
        let found = imports(
            r#"
            import value from "dual";
            const required = require("dual");
            require.resolve("dual");
            module.require("other");
            require(name);
            function nested() { return require("inside"); }
        "#,
            false,
        )
        .unwrap();
        let names: Vec<_> = found.iter().map(|import| (import.name.as_str(), import.kind)).collect();
        assert_eq!(
            names,
            [
                ("dual", ImportKind::Import),
                ("dual", ImportKind::Require),
                ("dual", ImportKind::Resolve),
                ("other", ImportKind::Require),
                ("inside", ImportKind::Require)
            ]
        );
    }

    #[test]
    fn sloppy_commonjs_and_literal_templates_are_scanned_as_scripts() {
        let found = imports(
            "#!/usr/bin/env node\nconst escape = '\\033'; require(`dep`); return;",
            true,
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].kind), ("dep", ImportKind::Require));
        assert!(imports("export const value = 1;", true).is_err());
        assert!(imports("return;", false).is_err());
    }

    #[test]
    fn a_syntax_error_gives_its_message() {
        assert!(imports("import from;", false).is_err());
    }
}
