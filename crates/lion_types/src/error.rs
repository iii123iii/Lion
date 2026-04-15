use thiserror::Error;

use crate::Type;

pub type Result<T> = std::result::Result<T, TypeError>;

#[derive(Debug, Error, Clone)]
pub enum TypeError {
    #[error("unknown type annotation '{name}'")]
    UnknownTypeAnnotation { name: String },
    #[error("unknown identifier '{name}'")]
    UnknownIdentifier { name: String },
    #[error("unknown function '{name}'")]
    UnknownFunction { name: String },
    #[error("Lion programs must define fn main()")]
    MissingMainFunction,
    #[error("could not infer expression type")]
    CouldNotInferExpressionType,
    #[error("could not infer for-loop iterator type")]
    CouldNotInferForLoopIteratorType,
    #[error("could not infer function signatures:\n{details}")]
    CouldNotInferFunctionSignatures { details: String },
    #[error("function '{name}' has inconsistent return types")]
    InconsistentReturnTypes { name: String },
    #[error("function '{name}' expects {expected} argument(s), got {actual}")]
    ArityMismatch {
        name: String,
        expected: usize,
        actual: usize,
    },
    #[error("{message}")]
    Message { message: String },
    #[error("expected {expected:?}, got {actual:?}")]
    ExpectedType { expected: Type, actual: Type },
}
