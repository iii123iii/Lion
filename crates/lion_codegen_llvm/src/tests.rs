use lion_hir::FnId;
use lion_mir::{
    BasicBlock, BlockId, LocalId, MirFunction, MirInst, MirLocal, MirLocalKind, MirProgram,
    MirTerminator,
};
use lion_types::Type;

use crate::emit_crate;

#[test]
fn emits_basic_runtime_linked_crate() {
    let program = MirProgram {
        functions: vec![MirFunction {
            id: FnId(0),
            name: "main".to_string(),
            params: vec![],
            locals: vec![MirLocal {
                id: LocalId(0),
                name_debug: "tmp".to_string(),
                ty: Type::String,
                kind: MirLocalKind::Temp,
            }],
            blocks: vec![BasicBlock {
                id: BlockId(0),
                insts: vec![MirInst::ConstString {
                    dst: LocalId(0),
                    value: "hello".to_string(),
                    span: Default::default(),
                }],
                terminator: MirTerminator::Return(None),
            }],
            entry: BlockId(0),
            return_type: Type::Unit,
        }],
    };

    let output = emit_crate(&program).expect("codegen");
    assert!(output.needs_lion_runtime);
    assert!(output.file("src/main.rs").is_some());
    assert!(output.file("src/user_code.rs").is_some());
}
