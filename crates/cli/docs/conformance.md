# CLI conformance

The same registry dispatches both binaries. The root workspace contains
`cli`, `cli-core`, `factory-daemon`, and `standards`. Standard-dependent
commands are compiled out with `--no-default-features`; both binaries still
provide `version`. The `factory` feature is opt-in and not part of the default
feature set; no factory command or listener is exposed yet.

## Architecture and checks

- `cli` registers the root command and the optional Standards group. Core owns
  generic registry, formatting, terminal interaction and authorization. It
  has no dependency on another workspace package.
- Standards separates the pure domain, application ports, and concrete
  infrastructure. Its bootstrap is the composition boundary; commands are
  adapters. Tests check the Cargo graph, parse Rust source, and exercise
  positive and negative fixture trees.
- Contract tests execute the real registered commands with fixture adapters
  and assert exit codes, streams, dry runs, confirmation and feature gates.
  The CLI process tests execute both compiled binaries, not a separate parser.
- The repository does not currently configure a complexity or file-size
  checker. CI reuses its Cargo formatting, Clippy, and test checks without
  adopting an unapproved threshold or external tool.

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked -p cli --no-default-features
```

## Command and flag matrix

`-h/--help` is available on all commands. The root also supports
`-V/--version`. `-o/--output` controls the output format: human is the default;
JSON is supported on all eight commands and raw only on `standards show`.
Global interaction switches are `-i/--interactive` and
`--non-interactive` (alias `--ni`), mutually exclusive. Explicit
interactive mode requires a TTY; JSON never prompts implicitly. `-v/--verbose`
enables detailed diagnostics for sync.

| Command | Alias | Other arguments and flags |
| --- | --- | --- |
| `version` | `v` | None |
| `standards list` | `s ls` | Source selectors |
| `standards show PATH` | `s sh PATH` | Source selectors; file bytes unchanged in raw mode; human and JSON expect UTF-8 |
| `standards versions` | `s v` | Source selectors; `--remote` or `--download VERSION`; `--refresh` requires download |
| `standards init` | `s i` | Source selectors and adoption flags below; dry run, confirmation and force |
| `standards update` | `s u` | Same flags as init; updates the existing adoption |
| `standards lock` | `s l` | Source selectors, `-p/--path DIR`, `-d/--dry-run`; no force or prompt |
| `standards sync [OWNER/NAME]` | `s sy` | `--all`, `--dry-run`, `--delete-unmanaged`, `--yes`, `--force`, repeatable `--keep PATTERN`, `--target current\|named`, `-v/--verbose` |

Source selectors are `-r/--repo OWNER/NAME`, `-b/--branch`, and `--rev REF`
(alias `--rv`). Branch and revision are mutually exclusive. Sync reads the
local labels file, never a source snapshot; its target is the positional repo
or the current GitHub origin. Use `--target` when an explicit target and the
origin disagree. Sync `--yes` and `--force` require `--delete-unmanaged`.
Force never substitutes for confirmation or disables protected labels.

Adoption flags for init/update:

- `-p/--path DIR`, `-d/--dry-run`, `-y/--yes`, `-f/--force`.
- `-c/--codeowners OWNERS`, `--keep-codeowners`, or `--no-codeowners`.
- `--policy`/`--no-policy`, `--status-comment`/`--no-status-comment`,
  `--comment-author LOGIN`, `--comment-token SECRET_NAME`,
  `--release`/`--no-release`, `--deploy`/`--no-deploy`, and
  `--conventions`/`--no-conventions`.
- `--handoff console|clipboard|none`; historical `--clipboard` and
  `--no-handoff` remain accepted.

The following examples are smoke-tested without network or repository writes:

```cli-smoke
alu v -o json
alu s --help
alu s ls --help
alu s sh --help
alu s v --help
alu s i --help
alu s u --help
alu s l --help
alu s sy --help
```

## Runtime API example

The application may register typed commands in a Core registry. This is a
compile-checked example; the real binaries also register the Standards group
when the feature is enabled.

```rust
use cli_core::{Command, CommandContext, CommandMetadata, CommandResult, Registry, RenderOutput};

#[derive(clap::Args)]
struct Input {
    #[arg(long)]
    name: String,
}

#[derive(serde::Serialize)]
struct Output {
    name: String,
}

impl RenderOutput for Output {
    fn render_human(&self, out: &mut dyn std::io::Write) -> std::io::Result<()> {
        writeln!(out, "{}", self.name)
    }
}

struct Example;
impl Command for Example {
    type Input = Input;
    type Output = Output;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("example", "Show a name.")
    }

    fn execute(&self, input: Input, _: &mut CommandContext<'_>) -> CommandResult<Output> {
        Ok(Output { name: input.name })
    }
}

let mut registry = Registry::new("demo", "1.0.0", "Typed command example");
registry.register(Example).unwrap();
let mut output = Vec::new();
let mut diagnostics = Vec::new();
let result = registry.run(["demo", "example", "--name", "Ailura"], &mut output, &mut diagnostics);
assert_eq!(result, std::process::ExitCode::SUCCESS);
assert_eq!(output, b"Ailura\n");
assert!(diagnostics.is_empty());
```
