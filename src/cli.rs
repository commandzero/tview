use std::ffi::OsString;

use clap::builder::styling::{AnsiColor, Styles};
use clap::{ArgAction, CommandFactory, Parser};

use crate::ingest::{
    source::SourceTarget, InputFormat, JsonPointer, ObjectMode, Quoting, SchemaScan,
    SourceOptionOverrides,
};
use crate::output::{ColorOutput, OutputFormat};
use crate::view::ColumnWidthMode;

const HELP_STYLES: Styles = Styles::styled()
    .header(AnsiColor::Magenta.on_default().bold())
    .usage(AnsiColor::Magenta.on_default().bold())
    .literal(AnsiColor::Cyan.on_default().bold())
    .placeholder(AnsiColor::Green.on_default());

#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(name = "tview", version, disable_help_subcommand = true, styles = HELP_STYLES)]
#[cfg_attr(
    all(feature = "sqlite", not(feature = "elasticsearch")),
    command(about = "View delimited, JSON, NDJSON, TOON, or local SQLite data.")
)]
#[cfg_attr(
    all(feature = "sqlite", feature = "elasticsearch"),
    command(about = "View delimited, JSON, NDJSON, TOON, SQLite, or Elasticsearch data.")
)]
#[cfg_attr(
    all(feature = "elasticsearch", not(feature = "sqlite")),
    command(about = "View delimited, JSON, NDJSON, TOON, or Elasticsearch data.")
)]
#[cfg_attr(
    not(any(feature = "sqlite", feature = "elasticsearch")),
    command(about = "View delimited, JSON, NDJSON, or TOON data.")
)]
pub struct Args {
    /// Local file, standard input marker '-', or remote source URL.
    pub filename: String,

    /// Run the interactive viewer. Combine with --output to serialize the final view on quit.
    #[arg(short = 'i', long = "interactive", action = ArgAction::SetTrue)]
    pub interactive: bool,

    /// Output serialization format.
    #[arg(short = 'o', long = "output", value_enum)]
    pub output: Option<OutputFormat>,

    /// Optional row count for the sorted color-table shortcut.
    #[arg(
        help = "Write a colored table, optionally limited to TOP_LINES after saved-view sorting",
        short = 't',
        long = "table-color",
        value_name = "TOP_LINES",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with_all = ["output", "color"]
    )]
    pub table_color: Option<Option<std::num::NonZeroUsize>>,

    /// Row count for the source-order preview shortcut.
    #[arg(
        help = "Preview TOP_LINES as a colored table in source order, without saved-view sorting",
        short = 'p',
        long = "preview",
        value_name = "TOP_LINES",
        conflicts_with_all = ["output", "color", "sorted", "top_lines", "table_color", "interactive"]
    )]
    pub preview: Option<std::num::NonZeroUsize>,

    /// Apply saved view sorting for direct table output [default: true].
    #[arg(long, action = ArgAction::Set)]
    pub sorted: Option<bool>,

    /// Preview at most this many data rows, excluding the header and summary.
    #[arg(short = 'n', long = "top-lines")]
    pub top_lines: Option<std::num::NonZeroUsize>,

    /// Color policy for serialized output.
    #[arg(long = "color", value_enum, default_value_t = ColorOutput::Auto)]
    pub color: ColorOutput,

    /// Encoding, if required.
    #[arg(short = 'e', long = "encoding")]
    pub encoding: Option<String>,

    /// CSV delimiter. Not typically necessary since automatic delimiter sniffing is used.
    #[arg(short = 'd', long = "delimiter")]
    pub delimiter: Option<String>,

    /// CSV quoting style, using Python csv.QUOTE_* names.
    #[arg(long = "quoting")]
    pub quoting: Option<String>,

    /// Initial cursor display position as y or y,x.
    #[arg(short = 's', long = "start_pos")]
    pub start_pos: Option<String>,

    /// Column width: 'max', 'mode', or an integer fixed width.
    #[arg(short = 'w', long = "width", default_value = "mode")]
    pub width: String,

    /// Force full handling of double-width characters for large files.
    #[arg(long = "double_width", action = ArgAction::SetTrue)]
    pub double_width: bool,

    /// Quote character.
    #[arg(short = 'q', long = "quote-char", default_value = "\"")]
    pub quote_char: String,

    /// Input format: auto, delimited, json, ndjson, toon, or an enabled native source.
    /// Auto recognizes TOON by .toon extension only; use --format toon for stdin.
    #[arg(long = "format", value_parser = parse_input_format)]
    pub format: Option<InputFormat>,

    /// RFC 6901 JSON Pointer selecting the table within each JSON or TOON document.
    #[arg(long = "json-path", value_parser = parse_json_pointer)]
    pub json_path: Option<JsonPointer>,

    /// Interpret a selected structured object as auto-detected, one record, or keyed entries.
    #[arg(long = "object-mode", value_parser = parse_object_mode)]
    pub object_mode: Option<ObjectMode>,

    /// Structured schema discovery policy.
    #[arg(long = "schema-scan", value_parser = parse_schema_scan)]
    pub schema_scan: Option<SchemaScan>,

    /// Source-native relation or target to open.
    #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
    #[arg(long = "table")]
    pub table: Option<String>,

    /// Complete native query in the language selected by the source format.
    #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
    #[arg(long = "query", conflicts_with = "table")]
    pub query: Option<String>,

    /// Force a saved view by canonical name.
    #[cfg(feature = "saved-views")]
    #[arg(long = "view", conflicts_with = "no_view")]
    pub view: Option<String>,

    /// Disable saved view discovery and application for this invocation.
    #[cfg(feature = "saved-views")]
    #[arg(long = "no-view", action = ArgAction::SetTrue)]
    pub no_view: bool,

    /// Extra positional arguments, including classic +y:x start positions.
    #[arg(trailing_var_arg = true)]
    pub extra: Vec<String>,
}

impl Args {
    #[must_use]
    pub fn parse_args() -> Self {
        Self::try_parse_args_from(std::env::args_os()).unwrap_or_else(|error| error.exit())
    }

    /// Parse CLI arguments, accepting a separate decimal count after `-t`.
    /// # Errors
    /// Returns an error if arguments are invalid or Clap requests help or version output.
    pub fn try_parse_args_from<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString>,
    {
        Self::try_parse_from(normalize_table_color_args(args.into_iter().map(Into::into)))
    }
}

// Clap's optional values consume filenames before type parsing. Keep its grammar
// equals-only, and attach only decimal counts here without reinterpreting other
// options' values or the trailing positional arguments.
fn normalize_table_color_args(args: impl Iterator<Item = OsString>) -> Vec<OsString> {
    let command = Args::command();
    let mut args = args.peekable();
    let mut normalized = Vec::new();
    normalized.extend(args.next());
    let mut seen_filename = false;
    while let Some(mut argument) = args.next() {
        if argument == "--" {
            normalized.push(argument);
            normalized.extend(args);
            break;
        }
        match shortcut_argument(&argument, &command) {
            ShortcutArgument::TableColor(prefix, suffix) => {
                if !suffix.is_empty() {
                    argument = format!("{prefix}={suffix}").into();
                } else if let Some(count) = args.next_if(|value| {
                    value.to_str().is_some_and(|value| {
                        !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
                    })
                }) {
                    argument.push("=");
                    argument.push(count);
                }
                normalized.push(argument);
            }
            ShortcutArgument::ValueOption => {
                normalized.push(argument);
                normalized.extend(args.next());
            }
            ShortcutArgument::Flag => normalized.push(argument),
            ShortcutArgument::Positional => {
                normalized.push(argument);
                if seen_filename {
                    normalized.extend(args);
                    break;
                }
                seen_filename = true;
            }
        }
    }
    normalized
}

enum ShortcutArgument<'a> {
    Flag,
    ValueOption,
    TableColor(&'a str, &'a str),
    Positional,
}

fn shortcut_argument<'a>(
    argument: &'a std::ffi::OsStr,
    command: &clap::Command,
) -> ShortcutArgument<'a> {
    let Some(text) = argument.to_str() else {
        return ShortcutArgument::Positional;
    };
    if text == "--table-color" {
        return ShortcutArgument::TableColor(text, "");
    }
    if let Some(long) = text.strip_prefix("--") {
        return if command
            .get_arguments()
            .any(|arg| arg.get_long() == Some(long) && arg.get_action().takes_values())
        {
            ShortcutArgument::ValueOption
        } else {
            ShortcutArgument::Flag
        };
    }
    if !text.starts_with('-') || text == "-" {
        return ShortcutArgument::Positional;
    }
    let mut chars = text.char_indices();
    chars.next();
    while let Some((_, short)) = chars.next() {
        let suffix = chars.as_str();
        if short == 't' {
            if suffix.is_empty() || suffix.starts_with(|ch: char| ch.is_ascii_digit()) {
                return ShortcutArgument::TableColor(text.split_at(chars.offset()).0, suffix);
            }
            if suffix.starts_with('=') {
                return ShortcutArgument::Flag;
            }
        } else {
            let Some(arg) = command
                .get_arguments()
                .find(|arg| arg.get_short() == Some(short))
            else {
                return ShortcutArgument::Flag;
            };
            if arg.get_action().takes_values() {
                return if suffix.is_empty() {
                    ShortcutArgument::ValueOption
                } else {
                    ShortcutArgument::Flag
                };
            }
        }
    }
    ShortcutArgument::Flag
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub target: SourceTarget,
    pub interactive: bool,
    pub output: Option<OutputFormat>,
    pub color: ColorOutput,
    pub sorted: Option<bool>,
    pub top_lines: Option<std::num::NonZeroUsize>,
    pub encoding: Option<String>,
    pub delimiter: Option<u8>,
    pub quoting: Option<Quoting>,
    pub start_position: StartPosition,
    pub width: ColumnWidthMode,
    pub double_width: bool,
    pub quote_char: u8,
    pub source_options: SourceOptionOverrides,
    #[cfg(feature = "saved-views")]
    pub saved_view: SavedViewSelection,
}

fn validate_context(
    #[cfg(feature = "elasticsearch")] args: &Args,
    target: &SourceTarget,
) -> Result<(), CliError> {
    if let Some(context) = target.elastic_context() {
        context
            .validate()
            .map_err(|error| CliError::InvalidContext(error.to_string()))?;
        #[cfg(not(feature = "elasticsearch"))]
        return Err(CliError::ElasticsearchUnavailable);
        #[cfg(feature = "elasticsearch")]
        {
            if let Some(format) = args
                .format
                .filter(|format| !matches!(format, InputFormat::Auto | InputFormat::Elasticsearch))
            {
                return Err(CliError::IncompatibleOptions {
                    format,
                    option: "an Elasticsearch context source",
                });
            }
            if context.table().is_some() {
                for (selected, option) in [
                    (args.table.is_some(), "--table"),
                    (args.query.is_some(), "--query"),
                ] {
                    if selected {
                        return Err(CliError::ConflictingOptions {
                            option: "a context table suffix",
                            other: option,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

fn resolve_cli_format(
    args: &Args,
    #[cfg(feature = "elasticsearch")] target: &SourceTarget,
) -> Result<Option<InputFormat>, CliError> {
    let delimited_option_selected = args.encoding.is_some()
        || args.delimiter.is_some()
        || args.quoting.is_some()
        || args.quote_char != "\"";
    let explicit_format = args.format;
    #[cfg(feature = "elasticsearch")]
    let explicit_format = if target.elastic_context().is_some() {
        Some(InputFormat::Elasticsearch)
    } else {
        explicit_format
    };
    if let Some(format) = explicit_format
        .filter(|&format| delimited_option_selected && format_rejects_delimited_options(format))
    {
        return Err(CliError::IncompatibleOptions {
            format,
            option: "delimited parsing options",
        });
    }
    if args.json_path.is_some()
        && (explicit_format == Some(InputFormat::Delimited) || delimited_option_selected)
    {
        return Err(CliError::IncompatibleOptions {
            format: InputFormat::Delimited,
            option: "--json-path",
        });
    }
    if let Some(format @ (InputFormat::Delimited | InputFormat::Ndjson)) =
        explicit_format.filter(|_| {
            matches!(
                args.object_mode,
                Some(ObjectMode::Record | ObjectMode::Entries)
            )
        })
    {
        return Err(CliError::IncompatibleOptions {
            format,
            option: "--object-mode",
        });
    }
    #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
    if let Some(
        format @ (InputFormat::Delimited
        | InputFormat::Json
        | InputFormat::Ndjson
        | InputFormat::Toon),
    ) = explicit_format
    {
        for (selected, option) in [
            (args.table.is_some(), "--table"),
            (args.query.is_some(), "--query"),
        ] {
            if selected {
                return Err(CliError::IncompatibleOptions { format, option });
            }
        }
    }
    // Explicit delimited parsing options must outrank a saved structured
    // format. Keep the format automatic so SQLite signatures still win
    // during source probing.
    Ok(explicit_format.or_else(|| delimited_option_selected.then_some(InputFormat::Auto)))
}

impl Config {
    /// # Errors
    /// Returns an error if a value is invalid or the requested options conflict.
    pub fn from_args(args: Args) -> Result<Self, CliError> {
        let target = SourceTarget::from_cli_value(&args.filename);
        validate_context(
            #[cfg(feature = "elasticsearch")]
            &args,
            &target,
        )?;
        let table_color_limit = args.table_color.flatten();
        if table_color_limit.is_some() {
            for (selected, option) in [
                (args.sorted.is_some(), "--sorted"),
                (args.top_lines.is_some(), "--top-lines"),
            ] {
                if selected {
                    return Err(CliError::ConflictingOptions {
                        option: "--table-color <TOP_LINES>",
                        other: option,
                    });
                }
            }
        }
        let resolved_cli_format = resolve_cli_format(
            &args,
            #[cfg(feature = "elasticsearch")]
            &target,
        )?;
        #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
        let table = target
            .elastic_context()
            .and_then(|context| context.table())
            .map(str::to_owned)
            .or(args.table);
        #[cfg(not(any(feature = "sqlite", feature = "elasticsearch")))]
        let table = None;
        #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
        let native_query = args.query;
        #[cfg(not(any(feature = "sqlite", feature = "elasticsearch")))]
        let native_query = None;
        Ok(Self {
            target,
            interactive: args.interactive,
            output: if args.table_color.is_some() || args.preview.is_some() {
                Some(OutputFormat::Table)
            } else {
                args.output
            },
            color: if args.table_color.is_some() || args.preview.is_some() {
                ColorOutput::Always
            } else {
                args.color
            },
            sorted: args
                .preview
                .map(|_| false)
                .or(table_color_limit.map(|_| true))
                .or(args.sorted),
            top_lines: args.preview.or(table_color_limit).or(args.top_lines),
            encoding: args.encoding,
            delimiter: args.delimiter.as_deref().map(parse_byte_char).transpose()?,
            quoting: args.quoting.as_deref().map(parse_quoting).transpose()?,
            start_position: parse_start_position(args.start_pos.as_deref(), &args.extra)?,
            width: parse_width(&args.width)?,
            double_width: args.double_width,
            quote_char: parse_ascii_char(&args.quote_char, "quote character")?,
            source_options: SourceOptionOverrides {
                format: resolved_cli_format,
                json_path: args.json_path,
                object_mode: args.object_mode,
                schema_scan: args.schema_scan,
                table,
                native_query,
                ..SourceOptionOverrides::default()
            },
            #[cfg(feature = "saved-views")]
            saved_view: SavedViewSelection::from_args(args.view, args.no_view),
        })
    }
}

fn format_rejects_delimited_options(format: InputFormat) -> bool {
    match format {
        InputFormat::Json | InputFormat::Ndjson | InputFormat::Toon => true,
        #[cfg(feature = "sqlite")]
        InputFormat::Sqlite => true,
        #[cfg(feature = "elasticsearch")]
        InputFormat::Elasticsearch => true,
        InputFormat::Auto | InputFormat::Delimited => false,
    }
}

#[cfg(feature = "saved-views")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedViewSelection {
    Auto,
    Force(String),
    Disabled,
}

#[cfg(feature = "saved-views")]
impl SavedViewSelection {
    fn from_args(view: Option<String>, no_view: bool) -> Self {
        if no_view {
            Self::Disabled
        } else if let Some(view) = view {
            Self::Force(crate::saved_views::normalize_view_name(&view))
        } else {
            Self::Auto
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartPosition {
    pub row: usize,
    pub column: Option<usize>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CliError {
    #[error("{0}")]
    InvalidContext(String),
    #[error("Elasticsearch context sources require a build with Elasticsearch support")]
    ElasticsearchUnavailable,
    #[error("invalid start position '{value}'")]
    InvalidStartPosition { value: String },
    #[error("invalid column width '{value}'")]
    InvalidWidth { value: String },
    #[error("invalid quoting style '{value}'")]
    InvalidQuoting { value: String },
    #[error("invalid {what} '{value}'")]
    InvalidChar { what: &'static str, value: String },
    #[error("{option} cannot be used with {other}")]
    ConflictingOptions {
        option: &'static str,
        other: &'static str,
    },
    #[error("{option} cannot be used with {format} input")]
    IncompatibleOptions {
        format: InputFormat,
        option: &'static str,
    },
}

fn parse_input_format(value: &str) -> Result<InputFormat, String> {
    value
        .parse::<InputFormat>()
        .map_err(|error| error.to_string())
}

fn parse_json_pointer(value: &str) -> Result<JsonPointer, String> {
    value
        .parse::<JsonPointer>()
        .map_err(|error| error.to_string())
}

fn parse_schema_scan(value: &str) -> Result<SchemaScan, String> {
    value
        .parse::<SchemaScan>()
        .map_err(|error| error.to_string())
}

fn parse_object_mode(value: &str) -> Result<ObjectMode, String> {
    value
        .parse::<ObjectMode>()
        .map_err(|error| error.to_string())
}

fn parse_start_position(normal: Option<&str>, extra: &[String]) -> Result<StartPosition, CliError> {
    if let Some(value) = normal {
        return parse_normal_start_position(value);
    }

    if let Some(value) = extra.iter().find(|value| value.starts_with('+')) {
        return parse_classic_start_position(value);
    }

    Ok(StartPosition::default())
}

fn parse_normal_start_position(value: &str) -> Result<StartPosition, CliError> {
    let mut parts = value.split(',');
    let row = parse_optional_usize(parts.next().unwrap_or_default(), value)?;
    let column = parts
        .next()
        .map(|part| parse_optional_usize(part, value))
        .transpose()?;
    if parts.next().is_some() {
        return Err(CliError::InvalidStartPosition {
            value: value.to_owned(),
        });
    }
    Ok(StartPosition { row, column })
}

fn parse_classic_start_position(value: &str) -> Result<StartPosition, CliError> {
    let value_without_plus = value.trim_start_matches('+');
    let mut parts = value_without_plus.split(':');
    let row = parse_optional_usize(parts.next().unwrap_or_default(), value)?;
    let column = parts
        .next()
        .map(|part| parse_optional_usize(part, value))
        .transpose()?
        .or(Some(0));
    if parts.next().is_some() {
        return Err(CliError::InvalidStartPosition {
            value: value.to_owned(),
        });
    }
    Ok(StartPosition { row, column })
}

fn parse_optional_usize(part: &str, full_value: &str) -> Result<usize, CliError> {
    if part.is_empty() {
        return Ok(0);
    }
    part.parse().map_err(|_| CliError::InvalidStartPosition {
        value: full_value.to_owned(),
    })
}

fn parse_width(value: &str) -> Result<ColumnWidthMode, CliError> {
    match value {
        "mode" => Ok(ColumnWidthMode::Mode),
        "max" => Ok(ColumnWidthMode::Max),
        _ => {
            let width = value.parse::<u16>().map_err(|_| CliError::InvalidWidth {
                value: value.to_owned(),
            })?;
            if width == 0 {
                return Err(CliError::InvalidWidth {
                    value: value.to_owned(),
                });
            }
            Ok(ColumnWidthMode::Fixed(width))
        }
    }
}

fn parse_quoting(value: &str) -> Result<Quoting, CliError> {
    match value {
        "QUOTE_MINIMAL" => Ok(Quoting::Minimal),
        "QUOTE_NONNUMERIC" => Ok(Quoting::NonNumeric),
        "QUOTE_ALL" => Ok(Quoting::All),
        "QUOTE_NONE" => Ok(Quoting::None),
        _ => Err(CliError::InvalidQuoting {
            value: value.to_owned(),
        }),
    }
}

fn parse_byte_char(value: &str) -> Result<u8, CliError> {
    if value == r"\t" {
        return Ok(b'\t');
    }
    parse_ascii_char(value, "delimiter")
}

fn parse_ascii_char(value: &str, what: &'static str) -> Result<u8, CliError> {
    let ch = parse_char(value, what)?;
    if ch.is_ascii() {
        u8::try_from(ch).map_err(|_| CliError::InvalidChar {
            what,
            value: value.to_owned(),
        })
    } else {
        Err(CliError::InvalidChar {
            what,
            value: value.to_owned(),
        })
    }
}

fn parse_char(value: &str, what: &'static str) -> Result<char, CliError> {
    let mut chars = value.chars();
    let Some(ch) = chars.next() else {
        return Err(CliError::InvalidChar {
            what,
            value: value.to_owned(),
        });
    };
    if chars.next().is_none() {
        Ok(ch)
    } else {
        Err(CliError::InvalidChar {
            what,
            value: value.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn preview_options_require_explicit_valid_values() {
        for args in [
            vec!["tview", "--sorted", "data.csv"],
            vec!["tview", "--sorted", "yes", "data.csv"],
            vec!["tview", "-n", "0", "data.csv"],
            vec!["tview", "-n", "-1", "data.csv"],
            vec!["tview", "-n", "1.5", "data.csv"],
            vec!["tview", "-n", "99999999999999999999999999", "data.csv"],
            vec!["tview", "data.csv", "-n"],
        ] {
            assert!(Args::try_parse_from(args).is_err());
        }
        for flag in ["-n", "--top-lines"] {
            let config = parse(&["tview", "--sorted", "false", flag, "30", "data.csv"]);
            assert_eq!(config.sorted, Some(false));
            assert_eq!(config.top_lines.unwrap().get(), 30);
        }
        assert_eq!(parse(&["tview", "data.csv"]).sorted, None);
        assert_eq!(parse(&["tview", "data.csv"]).top_lines, None);
    }

    fn parse(args: &[&str]) -> Config {
        let args = Args::try_parse_args_from(args.iter().copied()).expect("parse args");
        Config::from_args(args).expect("config")
    }

    fn parse_config_error(args: &[&str]) -> CliError {
        let args = Args::try_parse_args_from(args.iter().copied()).expect("parse args");
        Config::from_args(args).expect_err("config error")
    }

    #[cfg(feature = "elasticsearch")]
    #[test]
    fn context_sources_supply_format_and_literal_selection() {
        for source in [".es://logs-*", ".production.us-west.elasticsearch://logs-*"] {
            let config = parse(&["tview", source]);
            assert_eq!(
                config.source_options.format,
                Some(InputFormat::Elasticsearch)
            );
            assert_eq!(config.source_options.table.as_deref(), Some("logs-*"));
            assert_eq!(config.source_options.native_query, None);
        }
        let config = parse(&[
            "tview",
            ".es://",
            "--format",
            "auto",
            "--query",
            "FROM logs-*",
        ]);
        assert_eq!(
            config.source_options.format,
            Some(InputFormat::Elasticsearch)
        );
        assert_eq!(config.source_options.table, None);
        assert_eq!(
            config.source_options.native_query.as_deref(),
            Some("FROM logs-*")
        );
    }

    #[cfg(feature = "elasticsearch")]
    #[test]
    fn context_sources_reject_competing_cli_choices() {
        assert!(matches!(
            parse_config_error(&["tview", ".es://", "--format", "json"]),
            CliError::IncompatibleOptions { .. }
        ));
        for option in ["--table", "--query"] {
            assert!(matches!(
                parse_config_error(&["tview", ".es://logs-*", option, "logs-*"]),
                CliError::ConflictingOptions { .. }
            ));
        }
    }

    #[cfg(not(feature = "elasticsearch"))]
    #[test]
    fn context_sources_report_unavailable_before_source_opening() {
        for source in [".es://", ".production.elasticsearch://logs-*"] {
            assert_eq!(
                parse_config_error(&["tview", source]),
                CliError::ElasticsearchUnavailable
            );
        }
    }

    #[test]
    fn default_width_is_mode() {
        let config = parse(&["tview", "examples/data/data_ohlcv.csv"]);
        assert_eq!(config.width, ColumnWidthMode::Mode);
    }

    #[test]
    fn parses_composable_runtime_and_output_options() {
        let automatic = parse(&["tview", "examples/data/data_ohlcv.csv"]);
        assert!(!automatic.interactive);
        assert_eq!(automatic.output, None);
        assert_eq!(automatic.color, ColorOutput::Auto);

        let interactive = parse(&["tview", "-i", "examples/data/data_ohlcv.csv"]);
        assert!(interactive.interactive);
        assert_eq!(interactive.output, None);

        let direct = parse(&["tview", "-o", "table", "examples/data/data_ohlcv.csv"]);
        assert!(!direct.interactive);
        assert_eq!(direct.output, Some(OutputFormat::Table));

        let composed = parse(&[
            "tview",
            "--interactive",
            "--output",
            "table",
            "--color",
            "always",
            "examples/data/data_ohlcv.csv",
        ]);
        assert!(composed.interactive);
        assert_eq!(composed.output, Some(OutputFormat::Table));
        assert_eq!(composed.color, ColorOutput::Always);
    }

    #[test]
    fn table_color_shortcut_matches_explicit_output_options() {
        for flag in ["-t", "--table-color"] {
            let shortcut = parse(&["tview", flag, "data.csv"]);
            let explicit = parse(&[
                "tview", "--color", "always", "--output", "table", "data.csv",
            ]);
            assert_eq!(shortcut, explicit);
            for stdout_is_terminal in [false, true] {
                assert_eq!(
                    crate::output::resolve_execution_mode(
                        shortcut.interactive,
                        shortcut.output,
                        stdout_is_terminal,
                    ),
                    crate::output::ExecutionMode::Batch(OutputFormat::Table),
                );
            }
        }
    }

    #[test]
    fn table_color_shortcut_composes_with_interactive_and_preview_options() {
        assert_eq!(
            parse(&["tview", "-it", "data.csv"]),
            parse(&["tview", "-i", "--color", "always", "--output", "table", "data.csv"]),
        );
        for flag in ["-t", "--table-color"] {
            assert_eq!(
                parse(&["tview", flag, "--sorted", "false", "-n", "2", "data.csv"]),
                parse(&[
                    "tview", "--color", "always", "--output", "table", "--sorted", "false", "-n",
                    "2", "data.csv",
                ]),
            );
        }
    }

    #[test]
    fn preview_shortcuts_match_explicit_options() {
        let preview = parse(&[
            "tview",
            "--output",
            "table",
            "--color",
            "always",
            "--sorted",
            "false",
            "--top-lines",
            "10",
            "data.csv",
        ]);
        for flags in [
            vec!["-p", "10"],
            vec!["--preview", "10"],
            vec!["-p10"],
            vec!["--preview=10"],
        ] {
            let args = [vec!["tview"], flags.clone(), vec!["data.csv"]].concat();
            assert_eq!(parse(&args), preview);
            assert_eq!(parse(&[vec!["tview", "data.csv"], flags].concat()), preview);
        }
        let sorted = parse(&[
            "tview",
            "--output",
            "table",
            "--color",
            "always",
            "--sorted",
            "true",
            "--top-lines",
            "10",
            "data.csv",
        ]);
        for flags in [
            vec!["-t", "10"],
            vec!["--table-color", "10"],
            vec!["-t10"],
            vec!["-t=10"],
            vec!["--table-color=10"],
        ] {
            assert_eq!(
                parse(&[vec!["tview"], flags.clone(), vec!["data.csv"]].concat()),
                sorted
            );
            assert_eq!(parse(&[vec!["tview", "data.csv"], flags].concat()), sorted);
        }
    }

    #[test]
    fn table_color_normalization_preserves_other_argument_values_and_trailing_args() {
        for args in [
            vec!["tview", "--encoding", "-t", "10", "data.csv"],
            vec!["tview", "--encoding=-t", "10", "data.csv"],
            vec!["tview", "-q-t", "10", "data.csv"],
            vec!["tview", "-q", "t", "10", "data.csv"],
            vec!["tview", "--", "-t", "10"],
            vec!["tview", "data.csv", "+2", "-t", "10"],
            vec!["tview", "data.csv", "extra", "-t10"],
        ] {
            let expected: Vec<OsString> = args.iter().map(OsString::from).collect();
            assert_eq!(
                normalize_table_color_args(expected.clone().into_iter()),
                expected
            );
        }
        for flag in ["-it", "-ti"] {
            assert_eq!(
                parse(&["tview", flag, "data.csv"]),
                parse(&["tview", "-i", "-t", "data.csv"]),
            );
        }
        assert_eq!(
            parse(&["tview", "-it", "10", "data.csv"]),
            parse(&["tview", "-i", "-t10", "data.csv"]),
        );
    }

    #[test]
    fn preview_shortcuts_preserve_classic_positions_and_reject_unknown_options() {
        let config = parse(&["tview", "data.csv", "-t", "+6:5"]);
        assert_eq!(
            config.start_position,
            StartPosition {
                row: 6,
                column: Some(5)
            }
        );
        assert_eq!(config.top_lines, None);
        for args in [
            vec!["tview", "data.csv", "--unknown"],
            vec!["tview", "data.csv", "--unknown", "-t", "10"],
        ] {
            let error = Args::try_parse_args_from(args).expect_err("unknown option");
            assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
        }
    }

    #[test]
    fn table_color_numeric_filenames_require_disambiguation() {
        for args in [vec!["tview", "-t", "--", "10"], vec!["tview", "10", "-t"]] {
            let config = parse(&args);
            assert_eq!(config.target, SourceTarget::from_cli_value("10"));
            assert_eq!(config.top_lines, None);
        }
        assert_eq!(parse(&["tview", "-t", "./10"]).top_lines, None);
        assert!(Args::try_parse_args_from(["tview", "-t", "10"]).is_err());
    }

    #[test]
    fn preview_shortcuts_reject_invalid_counts_and_conflicting_limits() {
        for flag in ["-p", "--preview", "-t", "--table-color"] {
            for count in ["0", "99999999999999999999999999"] {
                assert!(Args::try_parse_args_from(["tview", flag, count, "data.csv"]).is_err());
            }
        }
        for count in ["", "-1", "1.5", "abc"] {
            for flag in ["-t", "--table-color"] {
                assert!(Args::try_parse_args_from([
                    "tview",
                    &format!("{flag}={count}"),
                    "data.csv",
                ])
                .is_err());
            }
        }
        for (option, value) in [("--sorted", "false"), ("--top-lines", "2")] {
            assert_eq!(
                parse_config_error(&["tview", "-t", "10", option, value, "data.csv"]),
                CliError::ConflictingOptions {
                    option: "--table-color <TOP_LINES>",
                    other: option
                },
            );
        }
    }

    #[test]
    fn help_documents_preview_shortcuts() {
        let help = Args::command().render_long_help().to_string();
        assert!(help.contains("--preview <TOP_LINES>"));
        assert!(help.contains("Preview TOP_LINES"));
        assert!(help.contains("limited to TOP_LINES"));
        assert!(help.contains("--table-color[=<TOP_LINES>]"));
    }

    #[test]
    fn table_color_shortcut_rejects_explicit_output_and_color_options() {
        for flag in ["-t", "--table-color"] {
            for (option, value) in [
                ("--output", "table"),
                ("--output", "json"),
                ("--output", "jsonl"),
                ("--color", "auto"),
                ("--color", "always"),
                ("--color", "never"),
            ] {
                for args in [
                    vec!["tview", flag, option, value, "data.csv"],
                    vec!["tview", option, value, flag, "data.csv"],
                ] {
                    let error = Args::try_parse_from(args).expect_err("conflicting options");
                    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
                }
            }
        }
    }

    #[test]
    fn rejects_runtime_names_and_unknown_output_formats() {
        assert!(
            Args::try_parse_from(["tview", "--output", "tui", "examples/data/data_ohlcv.csv"])
                .is_err()
        );
        assert!(Args::try_parse_from([
            "tview",
            "--output",
            "markdown",
            "examples/data/data_ohlcv.csv"
        ])
        .is_err());
        assert!(Args::try_parse_from([
            "tview",
            "--color",
            "sometimes",
            "examples/data/data_ohlcv.csv"
        ])
        .is_err());
    }

    #[test]
    fn rejects_zero_fixed_width() {
        assert_eq!(
            parse_config_error(&["tview", "--width", "0", "examples/data/data_ohlcv.csv"]),
            CliError::InvalidWidth {
                value: "0".to_owned()
            }
        );
    }

    #[test]
    fn rejects_non_ascii_quote_character() {
        assert_eq!(
            parse_config_error(&["tview", "--quote-char", "“", "examples/data/data_ohlcv.csv"]),
            CliError::InvalidChar {
                what: "quote character",
                value: "“".to_owned()
            }
        );
    }

    #[test]
    fn parses_readme_start_position() {
        let config = parse(&[
            "tview",
            "examples/data/data_ohlcv.csv",
            "--start_pos",
            "6,5",
            "--encoding",
            "utf-8",
        ]);
        assert_eq!(
            config.start_position,
            StartPosition {
                row: 6,
                column: Some(5)
            }
        );
        assert_eq!(config.encoding.as_deref(), Some("utf-8"));
    }

    #[test]
    fn rejects_start_position_with_extra_components() {
        assert_eq!(
            parse_config_error(&[
                "tview",
                "--start_pos",
                "1,2,3",
                "examples/data/data_ohlcv.csv"
            ]),
            CliError::InvalidStartPosition {
                value: "1,2,3".to_owned()
            }
        );
        assert_eq!(
            parse_config_error(&["tview", "examples/data/data_ohlcv.csv", "+1:2:3"]),
            CliError::InvalidStartPosition {
                value: "+1:2:3".to_owned()
            }
        );
    }

    #[test]
    fn parses_classic_start_position() {
        let config = parse(&["tview", "examples/data/data_ohlcv.csv", "+6:5"]);
        assert_eq!(
            config.start_position,
            StartPosition {
                row: 6,
                column: Some(5)
            }
        );
    }

    #[test]
    fn parses_classic_row_only_start_position() {
        let config = parse(&["tview", "examples/data/data_ohlcv.csv", "+6:"]);
        assert_eq!(
            config.start_position,
            StartPosition {
                row: 6,
                column: Some(0)
            }
        );
    }

    #[test]
    fn parses_mysql_pager_shape() {
        let config = parse(&["tview", "-d", r"\t", "--quoting", "QUOTE_NONE", "-"]);
        assert_eq!(config.target, SourceTarget::Stdin);
        assert_eq!(config.delimiter, Some(b'\t'));
        assert_eq!(config.quoting, Some(Quoting::None));
        assert_eq!(config.source_options.format, Some(InputFormat::Auto));
    }

    #[test]
    fn parses_source_open_options() {
        let config = parse(&[
            "tview",
            "--format",
            "json",
            "--json-path",
            "/hits/hits",
            "--schema-scan",
            "full",
            "--object-mode",
            "entries",
            "response.data",
        ]);
        assert_eq!(config.source_options.format, Some(InputFormat::Json));
        assert_eq!(
            config
                .source_options
                .json_path
                .as_ref()
                .expect("path")
                .segments(),
            ["hits", "hits"]
        );
        assert_eq!(config.source_options.schema_scan, Some(SchemaScan::Full));
        assert_eq!(config.source_options.object_mode, Some(ObjectMode::Entries));
    }

    #[test]
    fn toon_uses_structured_cli_options_without_delimited_or_native_options() {
        let config = parse(&[
            "tview",
            "--format",
            "toon",
            "--json-path",
            "/rows",
            "--object-mode",
            "entries",
            "--schema-scan",
            "full",
            "-",
        ]);
        assert_eq!(config.source_options.format, Some(InputFormat::Toon));
        assert_eq!(
            config
                .source_options
                .json_path
                .as_ref()
                .map(JsonPointer::as_str),
            Some("/rows")
        );
        assert_eq!(config.source_options.object_mode, Some(ObjectMode::Entries));
        assert_eq!(config.source_options.schema_scan, Some(SchemaScan::Full));
        for (option, value) in [
            ("--delimiter", ","),
            ("--encoding", "utf-8"),
            ("--quoting", "QUOTE_NONE"),
            ("--quote-char", "'"),
        ] {
            assert_eq!(
                parse_config_error(&["tview", "--format", "toon", option, value, "-"]),
                CliError::IncompatibleOptions {
                    format: InputFormat::Toon,
                    option: "delimited parsing options",
                }
            );
        }
        #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
        for (option, value) in [("--table", "records"), ("--query", "SELECT * FROM records")] {
            assert_eq!(
                parse_config_error(&["tview", "--format", "toon", option, value, "-"]),
                CliError::IncompatibleOptions {
                    format: InputFormat::Toon,
                    option,
                }
            );
        }
    }

    #[test]
    fn validates_object_mode_values_and_explicit_row_stream_conflicts() {
        assert!(Args::try_parse_from(["tview", "--object-mode", "rows", "response.json"]).is_err());
        for format in ["delimited", "ndjson"] {
            assert_eq!(
                parse_config_error(&[
                    "tview",
                    "--format",
                    format,
                    "--object-mode",
                    "entries",
                    "data"
                ]),
                CliError::IncompatibleOptions {
                    format: format.parse().expect("format"),
                    option: "--object-mode",
                }
            );
        }
    }

    #[test]
    fn help_documents_format_neutral_object_mode_values() {
        let help = Args::command().render_long_help().to_string();
        assert!(help.contains("--object-mode <OBJECT_MODE>"));
        assert!(help.contains("selected structured object"));
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn sqlite_feature_exposes_its_cli_surface() {
        let config = parse(&[
            "tview",
            "--format",
            "sqlite",
            "--table",
            "users",
            "application.db",
        ]);
        assert_eq!(config.source_options.format, Some(InputFormat::Sqlite));
        assert_eq!(config.source_options.table.as_deref(), Some("users"));
        let query = parse(&[
            "tview",
            "--format",
            "sqlite",
            "--query",
            "SELECT * FROM users",
            "application.db",
        ]);
        assert_eq!(
            query.source_options.native_query.as_deref(),
            Some("SELECT * FROM users")
        );

        let help = Args::command().render_long_help().to_string();
        assert!(help.contains("--table <TABLE>"));
        assert!(help.contains("--query <QUERY>"));
        assert!(help.contains("SQLite"));
    }

    #[cfg(any(feature = "sqlite", feature = "elasticsearch"))]
    #[test]
    fn native_query_and_table_conflict_at_argument_parsing() {
        assert!(Args::try_parse_from([
            "tview",
            "--table",
            "users",
            "--query",
            "SELECT * FROM users",
            "application.db"
        ])
        .is_err());
    }

    #[cfg(feature = "elasticsearch")]
    #[test]
    fn elasticsearch_feature_exposes_remote_target_and_query() {
        let config = parse(&[
            "tview",
            "https://elastic.example:9200",
            "--format",
            "elasticsearch",
            "--query",
            "FROM logs-* | LIMIT 10",
        ]);
        assert!(config.target.as_url().is_some());
        assert_eq!(
            config.source_options.format,
            Some(InputFormat::Elasticsearch)
        );
        assert_eq!(
            config.source_options.native_query.as_deref(),
            Some("FROM logs-* | LIMIT 10")
        );
    }

    #[cfg(all(feature = "elasticsearch", not(feature = "sqlite")))]
    #[test]
    fn elasticsearch_only_help_does_not_claim_sqlite_support() {
        let help = Args::command().render_long_help().to_string();
        assert!(help.contains("Elasticsearch"));
        assert!(!help.contains("SQLite"));
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn table_can_be_combined_with_explicit_auto_format() {
        let config = parse(&[
            "tview",
            "--format",
            "auto",
            "--table",
            "users",
            "application.db",
        ]);

        assert_eq!(config.source_options.format, Some(InputFormat::Auto));
        assert_eq!(config.source_options.table.as_deref(), Some("users"));
    }

    #[cfg(not(any(feature = "sqlite", feature = "elasticsearch")))]
    #[test]
    fn native_source_features_remove_their_cli_surface() {
        assert!(Args::try_parse_from(["tview", "--format", "sqlite", "application.db"]).is_err());
        assert!(Args::try_parse_from(["tview", "--table", "users", "application.db"]).is_err());
        assert!(Args::try_parse_from(["tview", "--query", "SELECT 1", "application.db"]).is_err());

        let help = Args::command().render_long_help().to_string();
        assert!(!help.contains("--table <TABLE>"));
        assert!(!help.contains("local SQLite"));
    }

    #[test]
    fn object_mode_does_not_imply_a_format_for_stdin() {
        let config = parse(&["tview", "--object-mode", "entries", "-"]);
        assert_eq!(config.target, SourceTarget::Stdin);
        assert_eq!(config.source_options.format, None);
        assert_eq!(config.source_options.object_mode, Some(ObjectMode::Entries));
    }

    #[test]
    fn elasticsearch_json_path_cli_opens_only_hit_rows() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/data/json/elasticsearch-response.json");
        let fixture_arg = fixture.to_string_lossy().into_owned();
        let config = parse(&[
            "tview",
            "--format",
            "json",
            "--json-path",
            "/hits/hits",
            &fixture_arg,
        ]);
        let options = crate::ingest::OpenOptions::merge(
            crate::ingest::OpenOptions::default(),
            &crate::ingest::SourceOptionOverrides::default(),
            &config.source_options,
        );
        let table =
            crate::ingest::open_source(crate::ingest::source::InputSource::Path(fixture), &options)
                .expect("open fixture")
                .into_implicit_table()
                .expect("table");
        let identities = table
            .definition
            .columns
            .iter()
            .filter_map(|column| match &column.source_identity {
                crate::table::ColumnSourceIdentity::StructuredPath(pointer) => {
                    Some(pointer.as_str())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(identities.contains(&"/_source/user/id"));
        assert!(!identities.iter().any(|path| path.contains("took")));
        assert!(!identities.iter().any(|path| path.contains("total")));
    }

    #[test]
    fn rejects_invalid_json_pointer_during_argument_parsing() {
        assert!(
            Args::try_parse_from(["tview", "--json-path", "hits/hits", "response.json"]).is_err()
        );
    }

    #[test]
    fn rejects_json_path_with_implicit_delimited_options() {
        let error = Config::from_args(
            Args::try_parse_from([
                "tview",
                "--json-path",
                "/rows",
                "--delimiter",
                "|",
                "response.data",
            ])
            .expect("arguments"),
        )
        .expect_err("incompatible options");

        assert!(matches!(
            error,
            CliError::IncompatibleOptions {
                format: InputFormat::Delimited,
                option: "--json-path"
            }
        ));
        assert_eq!(
            error.to_string(),
            "--json-path cannot be used with delimited input"
        );
    }

    #[test]
    fn explicit_delimited_options_override_saved_format_with_auto_resolution() {
        let config = parse(&["tview", "--delimiter", "|", "data.unknown"]);
        assert_eq!(config.source_options.format, Some(InputFormat::Auto));

        let options = crate::ingest::OpenOptions::merge(
            crate::ingest::OpenOptions::default(),
            &crate::ingest::SourceOptionOverrides {
                format: Some(InputFormat::Json),
                ..crate::ingest::SourceOptionOverrides::default()
            },
            &config.source_options,
        );
        assert_eq!(options.format, InputFormat::Auto);
    }

    #[test]
    fn rejects_delimited_options_with_structured_format() {
        assert_eq!(
            parse_config_error(&["tview", "--format", "json", "--delimiter", ",", "data.json"]),
            CliError::IncompatibleOptions {
                format: InputFormat::Json,
                option: "delimited parsing options"
            }
        );
        assert_eq!(
            parse_config_error(&[
                "tview",
                "--format",
                "delimited",
                "--json-path",
                "/rows",
                "data.csv"
            ]),
            CliError::IncompatibleOptions {
                format: InputFormat::Delimited,
                option: "--json-path"
            }
        );
    }

    #[cfg(feature = "saved-views")]
    #[test]
    fn parses_saved_view_selection_flags() {
        let config = parse(&[
            "tview",
            "--view",
            "cat-shards.yml",
            "examples/data/data.csv",
        ]);
        assert_eq!(
            config.saved_view,
            SavedViewSelection::Force("cat-shards".to_owned())
        );

        let config = parse(&["tview", "--no-view", "examples/data/data.csv"]);
        assert_eq!(config.saved_view, SavedViewSelection::Disabled);

        assert!(Args::try_parse_from([
            "tview",
            "--view",
            "cat-shards",
            "--no-view",
            "examples/data/data.csv"
        ])
        .is_err());
    }
}
