//! The module names that a JavaScript module imports, for `kvik compile`.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration, ImportExpression};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;

/// The names that the JavaScript module `javascript` imports, in the order of the source, each once: each static
/// `import`, each `export ... from`, and each `import()` of a string literal or of a template literal with no
/// expression, as `deno compile` follows them. An `import()` of another expression has no name here.
///
/// # Errors
///
/// Returns the first syntax error when `javascript` is not a valid module.
pub fn imports(javascript: &str) -> Result<Vec<String>, String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, javascript, SourceType::mjs()).parse();
    if let Some(error) = parsed.diagnostics.errors().next() {
        return Err(error.message.to_string());
    }
    let mut finder = Finder { names: Vec::new() };
    finder.visit_program(&parsed.program);
    Ok(finder.names)
}

/// Collects the names of the imports of a program.
struct Finder {
    names: Vec<String>,
}

impl Finder {
    fn add(&mut self, name: &str) {
        if !self.names.iter().any(|known| known == name) {
            self.names.push(name.to_owned());
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_import_declaration(&mut self, declaration: &ImportDeclaration<'a>) {
        self.add(&declaration.source.value);
    }

    fn visit_export_from_declaration(&mut self, declaration: &ExportFromDeclaration<'a>) {
        self.add(&declaration.source.value);
    }

    fn visit_export_all_declaration(&mut self, declaration: &ExportAllDeclaration<'a>) {
        self.add(&declaration.source.value);
    }

    fn visit_import_expression(&mut self, expression: &ImportExpression<'a>) {
        match &expression.source {
            Expression::StringLiteral(literal) => self.add(&literal.value),
            Expression::TemplateLiteral(template) if template.expressions.is_empty() => {
                if let Some(cooked) = template.quasis.first().and_then(|quasi| quasi.value.cooked.as_ref()) {
                    self.add(cooked);
                }
            }
            _ => {}
        }
        walk::walk_import_expression(self, expression);
    }
}

#[cfg(test)]
mod tests {
    use super::imports;

    #[test]
    fn each_static_and_literal_import_is_found_once_in_order() {
        let source = r#"
            import a from "./a.ts";
            import "./side.js";
            export { b } from "./b.ts";
            export * from "./c.ts";
            export * as d from "./d.ts";
            import { fs } from "kvik:fs";
            const e = await import("./e.ts");
            const f = await import(`./f.ts`);
            const g = await import(`./${name}.ts`);
            const h = await import(name);
            import again from "./a.ts";
            export const local = 1;
        "#;

        assert_eq!(
            imports(source).unwrap(),
            [
                "./a.ts",
                "./side.js",
                "./b.ts",
                "./c.ts",
                "./d.ts",
                "kvik:fs",
                "./e.ts",
                "./f.ts"
            ]
        );
    }

    #[test]
    fn a_syntax_error_gives_its_message() {
        assert!(imports("import from;").is_err());
    }
}
