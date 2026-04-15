use lion_ast::Span;
use lion_hir::FnId;
use lion_types::{Type, TypedFunction, TypedModule};

use crate::emit_crate;

#[test]
fn emits_basic_runtime_linked_crate() {
    let program = TypedModule {
        file_id: 0,
        functions: vec![TypedFunction {
            id: FnId(0),
            name: "main".to_string(),
            params: vec![],
            body: vec![],
            return_type: Type::Unit,
            span: Span::default(),
        }],
    };

    let output = emit_crate(&program).expect("codegen");
    assert!(output.needs_lion_runtime);
    assert!(output.file("src/main.rs").is_some());
    assert!(output.file("src/user_code.rs").is_some());
}
