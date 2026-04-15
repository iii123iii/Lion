use lion_lexer::lex;
use lion_parser::parse_module;
use lion_resolve::lower as lower_to_hir;

use crate::{Type, type_module};

fn typed_source(source: &str) -> crate::TypedModule {
    let tokens = lex(source).expect("lex");
    let ast = parse_module(&tokens).expect("parse");
    let hir = lower_to_hir(&ast).expect("resolve");
    type_module(&hir).expect("type")
}

#[test]
fn types_simple_helper_program() {
    let typed = typed_source(concat!(
        "fn helper(a: int, b: int):\n",
        "    return a + b\n",
        "fn main():\n",
        "    let value = helper(1, 2)\n",
        "    print(to_string(value))\n",
    ));
    assert_eq!(typed.functions.len(), 2);
    assert_eq!(typed.functions[0].return_type, Type::Integer);
}

#[test]
fn collects_multiple_type_errors() {
    let tokens = lex(concat!(
        "fn main():\n",
        "    let value = 1 + true\n",
        "    let other = len(1)\n",
    ))
    .expect("lex");
    let ast = parse_module(&tokens).expect("parse");
    let hir = lower_to_hir(&ast).expect("resolve");
    let bundle = type_module(&hir).expect_err("should fail");
    assert!(bundle.diagnostics.len() >= 2);
}

#[test]
fn infers_unit_for_fallthrough_function() {
    let typed = typed_source(concat!(
        "fn helper():\n",
        "    let value = 1\n",
        "fn main():\n",
        "    helper()\n",
    ));
    assert_eq!(typed.functions[0].return_type, Type::Unit);
}

#[test]
fn types_cross_component_helper_calls_without_panicking() {
    let typed = typed_source(concat!(
        "fn sum(values: int[]):\n",
        "    var total = 0\n",
        "    for value in values:\n",
        "        total = total + value\n",
        "    return total\n",
        "fn main():\n",
        "    let nums = [1, 2, 3]\n",
        "    let total = sum(nums)\n",
        "    print(to_string(total))\n",
    ));
    assert_eq!(typed.functions.len(), 2);
    assert_eq!(typed.functions[0].return_type, Type::Integer);
}
