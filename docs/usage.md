# Usage

`traceyc` runs the full compiler pipeline by default and writes an executable. Use `-S` to stop after code generation.

## Compile to an executable

```bash
./target/release/traceyc input.trc -o output
./output
echo "exit=$?"
```

Without `-o`, the executable is named `a.out`. Build the binary first with `cargo build --release`; use `cargo build` and `./target/debug/traceyc` for a debug build.

`traceyc` prints `Output: <path>` on success. Use `-V` for verbose stage logging to stderr.

## Emit assembly

```bash
./target/release/traceyc input.trc -S -o output.s
```

Without `-o`, assembly is written to stdout.

## CLI options

| Option | Effect |
|--------|--------|
| `-o`, `--output <file>` | Output executable or assembly file |
| `-S`, `--assembly` | Emit assembly and stop |
| `-I`, `--include <path>` | Add an include search directory |
| `-D`, `--define <macro>` | Define `NAME` as `1` or `NAME=value` |
| `-O0`..`-O3` | Optimization level (default `0`) |
| `--optimize <level>` | Same as `-O<level>` |
| `-Werror` | Treat every warning as an error |
| `-Werror=<flag>` | Treat one warning class as an error |
| `-Wno=<flag>` | Disable one warning class |
| `-Wtips` | Show fix-it tips |
| `--color`, `--color=always\|never`, `--no-color` | Control ANSI color |
| `-g` | Accepted; `.loc` directives are already emitted |
| `-V`, `--verbose` | Print argument, source, and stage timing details |
| `-v`, `--version` | Print version information |
| `-h`, `--help` | Print help |

`-Wall`, `-Wextra`, and `-Wpedantic` are accepted for GCC compatibility. All current warnings are enabled by default. Color is enabled automatically when stderr is a terminal. Output paths that are empty or contain a `..` component are rejected.

## Diagnostics and warnings

Diagnostics use GCC-style output:

```text
path:line:col: severity message [-Wflag]
    source line
    ^
```

Filter and promote warnings from the command line:

```bash
./target/release/traceyc test.trc -Werror
./target/release/traceyc test.trc -Werror=narrowing
./target/release/traceyc test.trc -Wno=narrowing   # narrowing is an error, so this does not silence it
./target/release/traceyc test.trc -Wtips
./target/release/traceyc test.trc --color=always
./target/release/traceyc test.trc --color=never
```

See [diagnostics.md](diagnostics.md) for severity rules and rendering details.

## Multiple input files

```bash
./target/release/traceyc a.trc b.trc -o program
```

Each input runs through its own pipeline instance. Labels are namespaced by input index, and the generated assembly blocks are concatenated before linking. Runtime helper routines are emitted once, with the last input.

## Include paths and macros

```bash
./target/release/traceyc test.trc -I include -D NAME=value -o test
```

`-I` adds an include directory to the search list. The driver also adds `lib`, `include`, `/usr/local/lib/tracey`, and existing directories named by `TRACEY_LIB_PATH` and `TRACEY_INCLUDE_PATH`. Environment paths that are not directories are ignored with a warning.

`-D NAME` defines `NAME` as `1`; `-D NAME=value` defines it as `value`. Command-line definitions are installed before source processing. A source `#define` can replace the same name later.

## Standard I/O

Output declarations:

```trc
print(...);                 // ints/chars as numbers, char*/strings as text
                            // print lowers only its first argument
printf(fmt, ...);           // %d and %s in a literal format string
puts(s);                    // write a char* followed by a newline
putchar(c);                 // write one byte
```

Input declarations:

```trc
int c = getchar();          // next byte, or -1 at end of input
int x = input_int();        // integer; returns 0 on EOF or parse failure
char buf[32];
input_str(buf, 32);         // read a line into a bounded buffer, return count
fget(buf);                  // read a line with no size limit
fgets(buf, 32);             // read a bounded line
scanf("%d", &x);            // read an integer
scanfs("%s", buf, 32);      // read a string into a bounded buffer
print(buf);
```

`scanf` and `scanfs` process one conversion. A leading `%d` reads an integer; any other conversion reads a string. `scanfs` takes the destination size after the pointer.

## Structs

```trc
struct Point
{
    int x;
    int y;
};

int main()
{
    struct Point p;
    p.x = 3;
    p.y = 4;
    return p.x + p.y;
}
```

Struct definitions are file-scope and must appear before use. Local struct variables support member reads and writes, including nested access such as `o.in.a`. Struct arrays, positional brace initializers, struct parameters by value, struct returns through the hidden `x8` result pointer, and struct pointers with `&`, `*`, and `->` are supported. Members are aligned with padding.

A member may be a fixed-size array or a pointer. Array members are indexed with `[]` and use the same eight-byte element slot model as local arrays. A `bool` array member is rejected by the parser.

## Function pointers

```trc
int add(int a, int b) { return a + b; }
int mul(int a, int b) { return a * b; }

int main()
{
    int (*op)(int, int);
    op = add;
    print(op(3, 4));   // 7
    op = mul;
    print(op(3, 4));   // 12
    return 0;
}
```

A function name decays to a function pointer. Function pointer parameters accept the same values.

## Manual toolchain

Run the stages yourself:

```bash
./target/release/traceyc test.trc -S -o test.s
./target/release/traceyas test.s test.o
./target/release/traceyld test.elf test.o
chmod +x test.elf
./test.elf
echo "exit=$?"
```

`traceyas` and `traceyld` accept the positional forms shown above. They also support `-o <path>`, `--help`, and `--version`. Both reject output paths containing an empty or `..` component.

## System assembler

To inspect or debug generated assembly with GNU tools:

```bash
./target/release/traceyc test.trc -S -o test.s
gcc test.s -o test
./test
```

This requires a host toolchain that can assemble AArch64 code.
