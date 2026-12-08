//! The format of a JavaScript file with no `"type"` in its package, and the exports of a CommonJS file that an ES
//! module imports, found as the patterns of Node's `cjs-module-lexer` find them.

use std::collections::HashMap;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, AssignmentExpression, AssignmentOperator, CallExpression, Expression, ObjectExpression,
    ObjectPropertyKind, PropertyKey, Statement, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;

/// The names that a CommonJS file exports, as an ES module that imports it sees them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommonJs {
    /// The names that the file sets on `exports` or `module.exports`, in order, each once.
    pub exports: Vec<String>,
    /// The names of the modules whose exports the file exports too, as `require` takes them.
    pub reexports: Vec<String>,
}

/// The exports of the CommonJS file `source`, or `None` when `source` has the syntax of an ES module: `import`,
/// `export`, `import.meta`, a top-level `await`, or a source that parses only as a module, as Node detects it. A
/// source that does not parse gives no names.
pub fn commonjs(source: &str) -> Option<CommonJs> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::unambiguous()).parse();
    if parsed.module_record.has_module_syntax || parsed.program.source_type.is_module() {
        return None;
    }
    let fails = |parsed: &oxc_parser::ParserReturn<'_>| parsed.diagnostics.errors().next().is_some();
    if fails(&parsed) && !fails(&Parser::new(&allocator, source, SourceType::mjs()).parse()) {
        return None;
    }
    let mut finder = Finder::default();
    finder.visit_program(&parsed.program);
    let mut found = finder.found;
    found.reexports.extend(finder.assigned_reexport);
    Some(found)
}

/// Collects the exports of a CommonJS program.
#[derive(Default)]
struct Finder {
    found: CommonJs,
    /// The module of the last `module.exports = require(..)`.
    assigned_reexport: Option<String>,
    /// The module of each top-level `var x = require(..)`, by the name of the variable, for Babel's re-export.
    required: HashMap<String, String>,
}

impl Finder {
    fn export(&mut self, name: &str) {
        if !self.found.exports.iter().any(|known| known == name) {
            self.found.exports.push(name.to_owned());
        }
    }

    /// The names of the object literal of `module.exports = { .. }`, up to the first property whose value is not a
    /// name: the lexer takes its name, and stops.
    fn object(&mut self, object: &ObjectExpression<'_>) {
        for property in &object.properties {
            match property {
                ObjectPropertyKind::ObjectProperty(property) if !property.computed => {
                    match &property.key {
                        PropertyKey::StaticIdentifier(key) => self.export(&key.name),
                        PropertyKey::StringLiteral(key) => self.export(&key.value),
                        _ => return,
                    }
                    if !property.shorthand && !matches!(property.value, Expression::Identifier(_)) {
                        return;
                    }
                }
                ObjectPropertyKind::SpreadProperty(spread) => match required(&spread.argument) {
                    Some(name) => self.found.reexports.push(name.to_owned()),
                    None => return,
                },
                ObjectPropertyKind::ObjectProperty(_) => return,
            }
        }
    }

    /// `Object.defineProperty(exports, 'x', { .. })` with a `value`, or a getter that returns a name or a member.
    fn define_property(&mut self, call: &CallExpression<'_>) {
        let [
            target,
            Argument::StringLiteral(name),
            Argument::ObjectExpression(descriptor),
        ] = call.arguments.as_slice()
        else {
            return;
        };
        if !target.as_expression().is_some_and(is_exports) {
            return;
        }
        let safe = descriptor.properties.iter().all(|property| {
            let ObjectPropertyKind::ObjectProperty(property) = property else {
                return false;
            };
            match property.key.static_name().as_deref() {
                Some("enumerable" | "value" | "configurable" | "writable") => true,
                Some("get") => getter_returns_a_name(&property.value),
                _ => false,
            }
        });
        if safe {
            self.export(&name.value);
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if assignment.operator == AssignmentOperator::Assign
            && let Some(member) = assignment.left.as_member_expression()
        {
            if member.object().without_parentheses().is_specific_id("exports")
                || member.object().is_specific_member_access("module", "exports")
            {
                if let Some(name) = member.static_property_name() {
                    self.export(name);
                }
            } else if member.is_specific_member_access("module", "exports") {
                match assignment.right.without_parentheses() {
                    Expression::ObjectExpression(object) => self.object(object),
                    right => {
                        if let Some(name) = required(right) {
                            self.assigned_reexport = Some(name.to_owned());
                        }
                    }
                }
            }
        }
        walk::walk_assignment_expression(self, assignment);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if call.callee.is_specific_member_access("Object", "defineProperty") {
            self.define_property(call);
        } else if is_export_star(&call.callee) {
            if let Some(name) = call
                .arguments
                .first()
                .and_then(Argument::as_expression)
                .and_then(required)
            {
                self.found.reexports.push(name.to_owned());
            }
        } else if let Some(member) = call.callee.as_member_expression()
            && member.static_property_name() == Some("forEach")
            && let Expression::CallExpression(keys) = member.object().without_parentheses()
            && keys.callee.is_specific_member_access("Object", "keys")
            && let Some(Argument::Identifier(object)) = keys.arguments.first()
            && let Some(name) = self.required.get(object.name.as_str())
        {
            self.found.reexports.push(name.clone());
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        if let Some(id) = declarator.id.get_binding_identifier()
            && let Some(init) = &declarator.init
        {
            let init = match init.without_parentheses() {
                Expression::CallExpression(wrapper) if !wrapper.callee.is_specific_id("require") => {
                    wrapper.arguments.first().and_then(Argument::as_expression)
                }
                init => Some(init),
            };
            if let Some(name) = init.and_then(required) {
                self.required.insert(id.name.to_string(), name.to_owned());
            }
        }
        walk::walk_variable_declarator(self, declarator);
    }
}

/// The module of `require('x')`.
fn required<'e>(expression: &'e Expression<'_>) -> Option<&'e str> {
    match expression.without_parentheses() {
        Expression::CallExpression(call) => call.common_js_require().map(|name| name.value.as_str()),
        _ => None,
    }
}

/// Whether `expression` is `exports` or `module.exports`.
fn is_exports(expression: &Expression<'_>) -> bool {
    expression.is_specific_id("exports") || expression.is_specific_member_access("module", "exports")
}

/// Whether `callee` is the export-star helper of TypeScript or Babel: `__export`, `__exportStar`, or one of them on a
/// helper object such as `tslib`.
fn is_export_star(callee: &Expression<'_>) -> bool {
    let name = match callee.without_parentheses() {
        Expression::Identifier(id) => Some(id.name.as_str()),
        expression => expression
            .as_member_expression()
            .and_then(oxc_ast::ast::MemberExpression::static_property_name),
    };
    matches!(name, Some("__export" | "__exportStar"))
}

/// Whether `value` is a getter that only returns an identifier or a member of one.
fn getter_returns_a_name(value: &Expression<'_>) -> bool {
    let Expression::FunctionExpression(function) = value.without_parentheses() else {
        return false;
    };
    let Some(body) = &function.body else {
        return false;
    };
    match body.statements.as_slice() {
        [Statement::ReturnStatement(statement)] => statement.argument.as_ref().is_some_and(|argument| {
            let mut expression = argument.without_parentheses();
            while let Some(member) = expression.as_member_expression() {
                if member.static_property_name().is_none() {
                    return false;
                }
                expression = member.object().without_parentheses();
            }
            matches!(expression, Expression::Identifier(_))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{CommonJs, commonjs};

    #[test]
    fn a_source_with_module_syntax_is_an_es_module() {
        assert_eq!(commonjs("import fs from 'node:fs';"), None);
        assert_eq!(commonjs("export const a = 1;"), None);
        assert_eq!(commonjs("console.log(import.meta.url);"), None);
        assert_eq!(commonjs("await Promise.resolve();"), None);
        assert_eq!(commonjs("for await (const line of lines) {}"), None);
        assert_eq!(commonjs("return;"), Some(CommonJs::default()));
        assert_eq!(
            commonjs("import('node:fs'); module.exports = 1;"),
            Some(CommonJs::default())
        );
    }

    #[test]
    fn the_patterns_of_the_lexer_give_their_names() {
        let source = r#"
            "use strict";
            Object.defineProperty(exports, "__esModule", { value: true });
            exports.a = 1;
            exports["b"] = 2;
            module.exports.c = 3;
            Object.defineProperty(exports, "d", { enumerable: true, get: function () { return lib.d; } });
            Object.defineProperty(exports, "e", { get: function () { return compute(); } });
            function later() { exports.f = 4; }
            __exportStar(require("./star"), exports);
            tslib.__exportStar(require("./tslib-star"), exports);
            var _babel = _interopRequireWildcard(require("./babel"));
            Object.keys(_babel).forEach(function (key) { exports[key] = _babel[key]; });
        "#;

        let found = commonjs(source).unwrap();

        assert_eq!(found.exports, ["__esModule", "a", "b", "c", "d", "f"]);
        assert_eq!(found.reexports, ["./star", "./tslib-star", "./babel"]);
    }

    #[test]
    fn an_object_literal_gives_its_names_up_to_the_first_property_of_another_value() {
        let source = "module.exports = { a, b: c, 'd': e, ...require('./spread'), f: call(), g };";

        let found = commonjs(source).unwrap();

        assert_eq!(found.exports, ["a", "b", "d", "f"]);
        assert_eq!(found.reexports, ["./spread"]);
    }

    #[test]
    fn only_the_last_assignment_of_a_require_reexports() {
        let source = "module.exports = require('./first'); module.exports = require('./last');";

        let found = commonjs(source).unwrap();

        assert_eq!(found.exports, Vec::<String>::new());
        assert_eq!(found.reexports, ["./last"]);
    }
}
