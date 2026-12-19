# Usage

By default, `traceyc` runs the full compiler pipeline and writes an executable.

## Compile to an executable

```bash
./rust/target/release/traceyc input.trc -o output
./output
echo "exit=$?"
```

Without `-o`, the executable is named `a.out`.

## Emit assembly instead

```bash
./rust/target/release/traceyc input.trc -S -o output.s
```

Without `-o`, assembly goes to stdout.

## Verbose mode

```bash
./rust/target/release/traceyc -V test.trc
```

## Diagnostics and warnings

Diagnostics use GCC-style output:

```
path:line:col: severity: message [-Wflag]
    source line
    ^
```

You can filter and promote warnings from the command line:

```bash
./rust/target/release/traceyc test.trc -Werror             # treat every warning as an error
./rust/target/release/traceyc test.trc -Werror=narrowing   # promote one warning class
./rust/target/release/traceyc test.trc -Wno=narrowing      # silence one warning class
./rust/target/release/traceyc test.trc -Wtips              # show fix-it tips
./rust/target/release/traceyc test.trc --color=always      # force ANSI color
./rust/target/release/traceyc test.trc --color=never       # disable ANSI color
```

`-Wall`, `-Wextra`, and `-Wpedantic` are accepted for GCC compatibility. All current warnings are enabled by default. Color is enabled automatically when stderr is a TTY (a terminal).

## Multiple input files

```bash
./rust/target/release/traceyc a.trc b.trc -o program
```

All inputs are compiled, and their assembly is concatenated before linking.

## Include paths and macros

```bash
./rust/target/release/traceyc test.trc -I include -D NAME=value -o test
```

`-I` adds a search directory for `#include`. `-D NAME` defines `NAME` as `1`
and `-D NAME=value` defines it as `value`, both before the source is read.
Command-line definitions seed the macro table directly, so they do not shift
diagnostic line numbers. A source `#define` for the same name overrides the
command-line value.

## Standard I/O

Output:

```trc
print(...);                 // variadic; ints/chars use print_int,
                            // char*/strings use print_str
printf(fmt, ...);           // %d and %s in a literal format string
puts(s);                    // write a char* followed by a newline
putchar(c);                 // write one character
```

Input (stdin only):

```trc
int c = getchar();          // next byte; -1 at end of input
int x = input_int();        // returns 0 on EOF or error
char buf[32];
input_str(buf, 32);         // reads a line, null-terminates, returns count
fget(buf);                  // reads a line with no size limit
fgets(buf, 32);             // reads a bounded line
scanf("%d", &x);            // reads an integer
scanfs("%s", buf, 32);      // reads a string into a bounded buffer
print(buf);
```

`scanf` reads a single value: a leading `%d` reads an integer, and any other conversion is read as a string. `scanfs` is the bounded variant and takes the destination buffer size after the pointer. Neither handles more than the first conversion.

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

A struct definition must appear at file scope, and its tag must be defined before use. Local struct variables support member read and write, including nested access through a struct-typed member (`o.in.a`). Struct arrays and initializers are supported. Struct parameters are passed by value (the callee receives a private copy), and struct return values are supported. Struct pointers work with `&`, `*`, and `->`. Members use natural alignment with padding.

A struct member may be a fixed-size array (`int vals[3];`) or a pointer
(`int *p;`). Array members are indexed with `[]` and use the same eight-byte
element-slot model as local arrays in this bootstrap stage.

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

A function name decays to a function pointer value, so it can be passed to a function-pointer parameter as well.

## Manual toolchain

If you want to drive the tools yourself:

```bash
./rust/target/release/traceyc test.trc -S -o test.s
./rust/target/release/traceyas test.s test.o
./rust/target/release/traceyld test.elf test.o
chmod +x test.elf
./test.elf
echo "exit=$?"
```

`traceyas` also accepts `-o <output.o>` with the input as a positional
argument, and `traceyld` accepts `-o <output.elf>` with the object files as
positional arguments. Both accept `--help` and `--version`.

## Using the system toolchain

```bash
./rust/target/release/traceyc test.trc -S -o test.s
gcc test.s -o test
./test
```

This only works on hosts where GCC can assemble AArch64.