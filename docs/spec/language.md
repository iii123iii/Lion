# Lion Language Spec

## Goals

Lion is a compiled, statically-typed language that produces native Windows executables.
Source is indentation-sensitive (4 spaces per level). A colon introduces a block.

## File layout

- Application manifest: `lion.toml`
- Source entry point: `src/main.lion`

---

## Declarations

### Functions

```lion
fn main():
    print("Hello from Lion!")

fn add(a: int, b: int):
    return a + b

fn greet(name: str):
    print("Hello, " + name)
```

Parameters require explicit type annotations (`int`, `str`, `bool`, `int[]`, `str[]`, `bool[]`).
Zero-parameter functions omit the parameter list content but still need `()`.

---

## Statements

| Syntax | Meaning |
|---|---|
| `let name = expr` | Immutable binding |
| `var name = expr` | Mutable binding |
| `name = expr` | Re-assignment (requires `var`) |
| `return expr` | Return a value |
| `return` | Return unit |
| `print(expr)` | Print to stdout |
| `if cond:` | Conditional |
| `elif cond:` | Additional branch |
| `else:` | Default branch |
| `while cond:` | Loop while condition holds |
| `for x in range(n):` | Iterate 0..n |
| `for x in range(s, e):` | Iterate s..e |
| `for x in values:` | Iterate over an array |
| `break` | Exit loop |
| `continue` | Next iteration |

### if / elif / else

```lion
if x > 10:
    print("big")
elif x == 10:
    print("ten")
else:
    print("small")
```

### while

```lion
var i = 0
while i < 5:
    print(to_string(i))
    i = i + 1
```

### for

```lion
for i in range(10):
    print(to_string(i))

for i in range(1, 6):
    print(to_string(i))

let nums = [1, 2, 3]
for n in nums:
    print(to_string(n))
```

---

## Expressions

### Literals

```lion
42          # integer
"hello"     # string
true        # bool
false       # bool
[1, 2, 3]   # int array
["a", "b"]  # string array
```

### Indexing

```lion
let nums = [10, 20, 30]
print(to_string(nums[1]))
```

### Arithmetic (integers)

```lion
a + b    # addition
a - b    # subtraction
a * b    # multiplication
a / b    # integer division
a % b    # modulo
-a       # negation
```

`+` also concatenates two strings.

### Comparison

```lion
a == b   a != b
a < b    a > b
a <= b   a >= b
```

### Boolean

```lion
a and b
a or b
not a
```

### Precedence (low → high)

1. `or`
2. `and`
3. `not`
4. `==  !=  <  >  <=  >=`
5. `+  -`
6. `*  /  %`
7. unary `-`
8. primary (literals, identifiers, array literals, calls, indexing, `(expr)`)

### Parentheses

```lion
let x = (1 + 2) * 3
```

---

## Types

| Lion annotation | Rust equivalent | Notes |
|---|---|---|
| `int` | `i64` | 64-bit signed integer |
| `str` | `String` | UTF-8 string |
| `bool` | `bool` | `true` / `false` |
| `int[]` | `Vec<i64>` | Growable integer array |
| `str[]` | `Vec<String>` | Growable string array |
| `bool[]` | `Vec<bool>` | Growable boolean array |
| *(none)* | `()` | Unit — functions that don't return a value |

---

## Built-in functions

### I/O

| Call | Returns | Description |
|---|---|---|
| `print(val)` | unit | Print to stdout |
| `read_text(path: str)` | str | Read file contents |
| `write_text(path: str, contents: str)` | unit | Write file |

### HTTP

| Call | Returns | Description |
|---|---|---|
| `http_get(url: str)` | str | HTTP GET (http:// only) |
| `http_post(url: str, body: str)` | str | HTTP POST |
| `json_get(text: str, key: str)` | str | Extract top-level JSON field |
| `http_get_json(url: str, key: str)` | str | GET + json_get |

### String operations

| Call | Returns | Description |
|---|---|---|
| `len(s: str)` | int | Character count |
| `len(items: T[])` | int | Array length |
| `concat(a: str, b: str)` | str | Concatenate (or use `+`) |
| `trim(s: str)` | str | Strip leading/trailing whitespace |
| `upper(s: str)` | str | Convert to uppercase |
| `lower(s: str)` | str | Convert to lowercase |
| `contains(s: str, needle: str)` | bool | Substring test |
| `starts_with(s: str, prefix: str)` | bool | Prefix test |
| `ends_with(s: str, suffix: str)` | bool | Suffix test |
| `replace(s: str, from: str, to: str)` | str | Replace all occurrences |
| `split_first(s: str, delim: str)` | str | Part before first delimiter |
| `substr(s: str, start: int, end: int)` | str | Substring by char index |
| `repeat(s: str, n: int)` | str | Repeat string n times |

### Conversions

| Call | Returns | Description |
|---|---|---|
| `to_string(val)` | str | Any value → string |
| `to_int(val)` | int | str/int → int |
| `to_bool(val)` | bool | str → bool |

### Arrays

| Call | Returns | Description |
|---|---|---|
| `int_array()` | `int[]` | Create an empty integer array |
| `str_array()` | `str[]` | Create an empty string array |
| `bool_array()` | `bool[]` | Create an empty boolean array |
| `push(items, value)` | unit | Append a value to a mutable array |
| `pop(items)` | element type | Remove and return the last item |

### Math

| Call | Returns | Description |
|---|---|---|
| `abs(n: int)` | int | Absolute value |
| `max(a: int, b: int)` | int | Larger value |
| `min(a: int, b: int)` | int | Smaller value |
| `pow(base: int, exp: int)` | int | Exponentiation |

### Control

| Call | Returns | Description |
|---|---|---|
| `exit(code: int)` | unit | Terminate with exit code |
| `range(n: int)` | — | For-loop iterator 0..n |
| `range(s: int, e: int)` | — | For-loop iterator s..e |

---

## Full example

```lion
fn factorial(n: int):
    var result = 1
    for i in range(1, n + 1):
        result = result * i
    return result

fn is_even(n: int):
    return n % 2 == 0

fn sum(values: int[]):
    var total = 0
    for value in values:
        total = total + value
    return total

fn main():
    let n = 10
    let fact = factorial(n)
    let nums = [2, 4, 6, 8]
    print("factorial of " + to_string(n) + " = " + to_string(fact))
    print("sum = " + to_string(sum(nums)))

    var i = 0
    while i < 5:
        if is_even(i):
            print(to_string(i) + " is even")
        else:
            print(to_string(i) + " is odd")
        i = i + 1
```

---

## Build model

`lion build` lowers Lion → generated Rust, then invokes `rustc --edition=2024` to produce a Windows `.exe`.
The long-term LLVM backend lives in `crates/lion_codegen_llvm` (name retained for historical reasons).
