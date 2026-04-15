#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    String,
    Integer,
    Bool,
    Server,
    Db,
    Array(Box<Type>),
    Unit,
    Error,
}

pub fn type_from_name(name: &str) -> Result<Type, String> {
    if let Some(inner) = name.strip_suffix("[]") {
        return Ok(Type::Array(Box::new(type_from_name(inner)?)));
    }

    match name {
        "int" => Ok(Type::Integer),
        "str" => Ok(Type::String),
        "bool" => Ok(Type::Bool),
        "server" => Ok(Type::Server),
        "db" => Ok(Type::Db),
        other => Err(format!("unknown type annotation `{other}`")),
    }
}
