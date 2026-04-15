use lion_lexer::lex;

use crate::parse_module;

#[test]
fn parses_hello_world() {
    let src = "fn main():\n    print(\"hello\")\n";
    let tokens = lex(src).expect("lex");
    let module = parse_module(&tokens).expect("parse");
    assert_eq!(module.functions.len(), 1);
    assert_eq!(module.functions[0].name.name, "main");
}

#[test]
fn parses_let_return_and_builtins() {
    let src = concat!(
        "fn main():\n",
        "    let body = http_get(\"http://example.com\")\n",
        "    write_text(\"out.txt\", body)\n",
        "    return body\n",
    );
    let tokens = lex(src).expect("lex");
    let module = parse_module(&tokens).expect("parse");
    assert_eq!(module.functions[0].body.len(), 3);
}

#[test]
fn parses_arithmetic_expression() {
    let src = "fn main():\n    let x = 1 + 2 * 3 - 4 / 2\n";
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse arithmetic");
}

#[test]
fn parses_if_elif_else() {
    let src = concat!(
        "fn main():\n",
        "    let x = 5\n",
        "    if x > 3:\n",
        "        print(\"big\")\n",
        "    elif x == 3:\n",
        "        print(\"three\")\n",
        "    else:\n",
        "        print(\"small\")\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse if/elif/else");
}

#[test]
fn parses_while_loop() {
    let src = concat!(
        "fn main():\n",
        "    var i = 0\n",
        "    while i < 10:\n",
        "        i = i + 1\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse while");
}

#[test]
fn parses_for_loop() {
    let src = concat!(
        "fn main():\n",
        "    for i in range(10):\n",
        "        print(to_string(i))\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse for");
}

#[test]
fn parses_function_with_params() {
    let src = concat!(
        "fn add(a: int, b: int):\n",
        "    return a + b\n",
        "fn main():\n",
        "    print(to_string(add(1, 2)))\n",
    );
    let tokens = lex(src).expect("lex");
    let module = parse_module(&tokens).expect("parse");
    assert_eq!(module.functions[0].params.len(), 2);
}

#[test]
fn parses_boolean_operators() {
    let src = concat!(
        "fn main():\n",
        "    let a = true\n",
        "    let b = false\n",
        "    let c = a and not b\n",
        "    let d = a or b\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse boolean ops");
}

#[test]
fn parses_arrays_and_indexing() {
    let src = concat!(
        "fn sum(values: int[]):\n",
        "    return values[0] + values[1]\n",
        "fn main():\n",
        "    let nums = [1, 2, 3]\n",
        "    print(to_string(sum(nums)))\n",
    );
    let tokens = lex(src).expect("lex");
    let module = parse_module(&tokens).expect("parse arrays");
    assert_eq!(module.functions[0].params[0].type_name, "int[]");
}

#[test]
fn parses_while_with_builtin_call_condition() {
    let src = concat!(
        "fn main():\n",
        "    server_bind(\"127.0.0.1\", 8080)\n",
        "    while server_next():\n",
        "        print(server_path())\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse while builtin call");
}

#[test]
fn parses_web_server_example_shape() {
    let src = concat!(
        "fn main():\n",
        "    server_bind(\"127.0.0.1\", 8080)\n",
        "    while server_next():\n",
        "        if server_path() == \"/\":\n",
        "            server_reply_html(200, \"<h1>Lion server</h1><p>Try /hello?name=world</p>\")\n",
        "        elif server_path() == \"/hello\":\n",
        "            let name = server_query(\"name\")\n",
        "            if len(name) == 0:\n",
        "                server_reply(400, \"missing name query parameter\")\n",
        "            else:\n",
        "                server_reply_with_type(200, \"text/plain\", concat(\"hello \", name))\n",
        "        elif server_path() == \"/api\":\n",
        "            server_reply_json(200, json_merge(json_str(\"name\", \"lion\"), json_int_val(\"port\", 8080)))\n",
        "        else:\n",
        "            server_reply(404, \"not found\")\n",
    );
    let tokens = lex(src).expect("lex");
    parse_module(&tokens).expect("parse web server");
}
