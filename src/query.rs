//! Compile once on edit. All views and exporters share the same immutable predicate.
use crate::model::{LevelMask, LogEntry};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime};
use regex::{Regex, RegexBuilder};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

pub type Processes = Arc<HashMap<String, String>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings {
    pub processes: Processes,
    pub mine: String,
    pub now: Option<NaiveDateTime>,
}

impl Bindings {
    pub fn process<'a>(&'a self, row: &'a LogEntry) -> &'a str {
        let name = row.field("process");
        if !name.is_empty() {
            return name;
        }
        self.processes
            .get(row.pid())
            .map(String::as_str)
            .unwrap_or("")
    }
    pub fn package<'a>(&'a self, row: &'a LogEntry) -> &'a str {
        for key in ["package", "bundle"] {
            let name = row.field(key);
            if !name.is_empty() {
                return name;
            }
        }
        let process = self.process(row);
        if !process.is_empty() {
            return process.split(':').next().unwrap_or("");
        }
        // Some HiLog formats include domain/bundle/tag, others just domain/tag.
        if !row.field("domain").is_empty() {
            if let Some((bundle, _)) = row.tag().split_once('/') {
                if bundle.contains('.') {
                    return bundle;
                }
            }
        }
        ""
    }
}

fn recent(row: &LogEntry, now: NaiveDateTime, seconds: i64) -> bool {
    let date = row.date();
    let time = row.time();
    let parsed = (|| {
        let t = NaiveTime::parse_from_str(time, "%H:%M:%S%.f").ok()?;
        let date = if date.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            let (month, day) = date.split_once(' ')?;
            let m = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .iter()
            .position(|v| v.eq_ignore_ascii_case(month))? as u32
                + 1;
            let y = now.year() - i32::from(m > now.month() + 6);
            NaiveDate::from_ymd_opt(y, m, day.trim().parse().ok()?)?
        } else if date.len() == 5 {
            let (month, day) = date.split_once('-')?;
            let (m, d) = (month.parse().ok()?, day.parse().ok()?);
            // Logcat normally omits the year. In January, December is last year.
            let y = now.year() - i32::from(m > now.month() + 6);
            NaiveDate::from_ymd_opt(y, m, d)?
        } else {
            NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?
        };
        Some(date.and_time(t))
    })();
    parsed.is_some_and(|t| t <= now && now - t <= chrono::Duration::seconds(seconds))
}

/// Flutter is a view over the existing stream. Do not drop unrelated rows at
/// capture time: native exceptions and platform channel logs remain available.
pub fn is_flutter(row: &LogEntry) -> bool {
    let tag = row.tag();
    let message = row.message().trim_start();
    tag.eq_ignore_ascii_case("flutter")
        || tag
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("flutter"))
            && (tag.as_bytes().get(7).is_some_and(u8::is_ascii_uppercase)
                || tag[7..].starts_with(['/', '.', '_', '-']))
        || message.starts_with("flutter:")
        || message.starts_with("[ERROR:flutter/")
        || message.starts_with("[ERROR:dart_vm_initializer")
        || message.starts_with("══╡ EXCEPTION CAUGHT BY ")
        || (message.starts_with('#') && message.contains(".dart:"))
}

pub fn stack_frame(row: &LogEntry) -> bool {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^\s*(?:flutter:\s*)?(?:at\s+\S+\s*\(.*\)|at\s+\S+:\d+:\d+|",
            r"Caused by:|Suppressed:|\.\.\. \d+ more|#\d+\s+pc\s+|",
            r"#\d+\s+.*(?:\.dart:\d+|dart:\S+:\d+)|<asynchronous suspension>)"
        ))
        .unwrap()
    });
    RE.is_match(row.message())
}

#[derive(Clone, Debug)]
pub struct Query {
    source: Arc<str>,
    root: Arc<Expr>,
    bindings: Bindings,
    pub uses_processes: bool,
    pub uses_mine: bool,
    pub uses_age: bool,
}

impl PartialEq for Query {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.bindings == other.bindings
    }
}
impl Eq for Query {}

#[derive(Debug)]
enum Expr {
    All(Vec<Expr>),
    Any(Vec<Expr>),
    Not(Box<Expr>),
    Level(LevelMask),
    Mine,
    Age(i64),
    Stack,
    Flutter(bool),
    Text(String, Regex),
}

impl Expr {
    fn any(&self, f: fn(&Self) -> bool) -> bool {
        match self {
            Self::All(items) | Self::Any(items) => items.iter().any(|e| e.any(f)),
            Self::Not(e) => e.any(f),
            _ => f(self),
        }
    }

    fn matches(&self, row: &LogEntry, ctx: &Bindings) -> bool {
        match self {
            Self::All(items) => items.iter().all(|e| e.matches(row, ctx)),
            Self::Any(items) => items.iter().any(|e| e.matches(row, ctx)),
            Self::Not(e) => !e.matches(row, ctx),
            Self::Level(min) => row.level.bits() >= min.bits(),
            Self::Age(seconds) => ctx.now.is_some_and(|now| recent(row, now, *seconds)),
            Self::Mine => !ctx.mine.is_empty() && ctx.package(row) == ctx.mine,
            Self::Stack => stack_frame(row),
            Self::Flutter(want) => is_flutter(row) == *want,
            Self::Text(key, re) => re.is_match(match key.as_str() {
                "line" => row.raw(),
                "package" | "bundle" => ctx.package(row),
                "process" => ctx.process(row),
                _ => row.field(key),
            }),
        }
    }
}

impl Query {
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn matches(&self, row: &LogEntry) -> bool {
        self.root.matches(row, &self.bindings)
    }

    pub fn bind(&mut self, ctx: &Bindings) {
        if self.uses_processes {
            self.bindings.processes = ctx.processes.clone();
            self.bindings.mine.clone_from(&ctx.mine);
        }
        if self.uses_age {
            self.bindings.now = ctx.now.or(self.bindings.now);
        }
    }

    pub fn compile(input: &str) -> Result<Option<Self>, String> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(None);
        }
        if input.len() > 4096 {
            return Err("Query exceeds 4096 bytes".into());
        }
        let mut p = Parser {
            tokens: lex(input)?.into_iter().peekable(),
        };
        let root = p.or(0)?;
        if p.tokens.next().is_some() {
            return Err("Unexpected ')'".into());
        }
        let uses_age = root.any(|e| matches!(e, Expr::Age(_)));
        let uses_mine = root.any(|e| matches!(e, Expr::Mine));
        let uses_processes = uses_mine || root.any(|e| {
            matches!(e, Expr::Text(k, _) if matches!(k.as_str(), "process" | "package" | "bundle"))
        });
        Ok(Some(Self {
            source: input.into(),
            uses_processes,
            uses_mine,
            uses_age,
            bindings: Bindings {
                now: uses_age.then(|| Local::now().naive_local()),
                ..Default::default()
            },
            root: Arc::new(root),
        }))
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Word(String),
}

fn lex(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = vec![];
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if tokens.len() >= 128 {
            return Err("Too many query terms".into());
        }
        let op = match c {
            '(' => Token::Open,
            ')' => Token::Close,
            '&' => Token::And,
            '|' => Token::Or,
            '-' | '!' => Token::Not,
            _ => {
                let mut word = String::new();
                let mut quoted = false;
                // An entirely quoted term is literal even when it contains a colon.
                if c == '"' {
                    word.push_str("message:");
                }
                while let Some(&ch) = chars.peek() {
                    if !quoted && (ch.is_whitespace() || "()&|".contains(ch)) {
                        break;
                    }
                    chars.next();
                    match ch {
                        '"' => quoted = !quoted,
                        '\\' if chars.peek() == Some(&'"') => {
                            chars.next();
                            word.push('"');
                        }
                        _ => word.push(ch),
                    }
                }
                if quoted {
                    return Err("Missing closing quote".into());
                }
                tokens.push(Token::Word(word));
                continue;
            }
        };
        chars.next();
        tokens.push(op);
    }
    Ok(tokens)
}

struct Parser {
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
}

impl Parser {
    fn eat(&mut self, token: Token) -> bool {
        self.tokens.next_if(|next| *next == token).is_some()
    }
    fn or(&mut self, depth: usize) -> Result<Expr, String> {
        let mut terms = vec![self.and(depth)?];
        while self.eat(Token::Or) {
            terms.push(self.and(depth)?);
        }
        Ok(Expr::Any(terms))
    }
    fn and(&mut self, depth: usize) -> Result<Expr, String> {
        let mut terms = vec![self.implicit(depth)?];
        while self.eat(Token::And) {
            terms.push(self.implicit(depth)?);
        }
        Ok(Expr::All(terms))
    }
    // Within a whitespace group, repeated positive keys are alternatives.
    // Negated terms, free text and parenthesized expressions stay independent.
    fn implicit(&mut self, depth: usize) -> Result<Expr, String> {
        let mut groups: Vec<(Option<String>, Vec<Expr>)> = vec![];
        loop {
            let negated = self.eat(Token::Not);
            let (key, expr) = match self.tokens.next() {
                Some(Token::Open) => {
                    if depth >= 16 {
                        return Err("Too many nested groups".into());
                    }
                    let expr = self.or(depth + 1)?;
                    if !self.eat(Token::Close) {
                        return Err("Missing ')'".into());
                    }
                    (None, expr)
                }
                Some(Token::Word(s)) => term(&s)?,
                _ => return Err("Expected a search term".into()),
            };
            if negated {
                groups.push((None, vec![Expr::Not(Box::new(expr))]));
            } else if let Some((_, terms)) =
                groups.iter_mut().find(|(k, _)| key.is_some() && k == &key)
            {
                terms.push(expr);
            } else {
                groups.push((key, vec![expr]));
            }
            if matches!(
                self.tokens.peek(),
                None | Some(Token::And | Token::Or | Token::Close)
            ) {
                break;
            }
        }
        Ok(Expr::All(
            groups
                .into_iter()
                .map(|(_, terms)| Expr::Any(terms))
                .collect(),
        ))
    }
}

fn term(word: &str) -> Result<(Option<String>, Expr), String> {
    let field = word.split_once(':');
    let (raw, value) = field.unwrap_or(("message", word));
    let key = raw
        .strip_suffix(['~', '='])
        .unwrap_or(raw)
        .to_ascii_lowercase();
    if value.is_empty() {
        return Err(format!("Missing value for {key}"));
    }
    let group = field.map(|_| key.clone());
    if raw.eq_ignore_ascii_case("age") {
        let error = "age: 30s / 5m / 1h / 2d";
        let factor = match value.as_bytes().last() {
            Some(b's') => 1,
            Some(b'm') => 60,
            Some(b'h') => 3600,
            Some(b'd') => 86400,
            _ => return Err(error.into()),
        };
        let count = value[..value.len() - 1].parse::<u32>().map_err(|_| error)?;
        if count == 0 {
            return Err(error.into());
        }
        return Ok((group, Expr::Age(i64::from(count) * factor)));
    }
    if (raw.eq_ignore_ascii_case("package") || raw.eq_ignore_ascii_case("bundle"))
        && value.eq_ignore_ascii_case("mine")
    {
        return Ok((group, Expr::Mine));
    }
    if raw.eq_ignore_ascii_case("framework") {
        let flutter = match value.to_ascii_lowercase().as_str() {
            "flutter" => true,
            "native" => false,
            _ => return Err("framework: flutter / native".into()),
        };
        return Ok((group, Expr::Flutter(flutter)));
    }
    if raw.eq_ignore_ascii_case("level") {
        let level = match value.to_ascii_lowercase().as_str() {
            "v" | "verbose" => LevelMask::V,
            "d" | "debug" => LevelMask::D,
            "i" | "info" => LevelMask::I,
            "w" | "warn" | "warning" => LevelMask::W,
            "e" | "error" => LevelMask::E,
            "f" | "fatal" | "a" | "assert" => LevelMask::F,
            _ => return Err("level: VERBOSE / DEBUG / INFO / WARN / ERROR / ASSERT".into()),
        };
        return Ok((group, Expr::Level(level)));
    }
    let (key, pattern) = if raw.eq_ignore_ascii_case("is") {
        let pattern = match value.to_ascii_lowercase().as_str() {
            "crash" => r"Unhandled Exception:|EXCEPTION CAUGHT BY .*LIBRARY|FATAL EXCEPTION:|Fatal signal \d+|Abort message:|Process .* has crashed|\*{3} \*{3} \*{3} \*{3}".to_owned(),
            "stacktrace" => return Ok((group,Expr::Stack)),
            _ => return Err("is:crash / is:stacktrace".into()),
        };
        ("message".into(), pattern)
    } else {
        if !matches!(
            key.as_str(),
            "tag"
                | "message"
                | "line"
                | "pid"
                | "tid"
                | "uid"
                | "domain"
                | "package"
                | "bundle"
                | "process"
        ) {
            return Err(format!("Unknown field: {raw}"));
        }
        let pattern = if raw.ends_with('~') {
            value.to_owned()
        } else if raw.ends_with('=') || matches!(key.as_str(), "pid" | "tid" | "uid") {
            format!(r"\A{}\z", regex::escape(value))
        } else {
            regex::escape(value)
        };
        (key, pattern)
    };
    let re = RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .size_limit(512 * 1024)
        .dfa_size_limit(128 * 1024)
        .build()
        .map_err(|e| e.to_string())?;
    Ok((group, Expr::Text(key, re)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::LogFormat, platform::Parser as LogParser};

    fn android(message: &str) -> LogEntry {
        crate::parser::parse_line(format!("12-05 10:30:00.123 1234 5678 E OkHttp: {message}")).0
    }

    fn matches(q: &str, entry: &LogEntry) -> bool {
        Query::compile(q).unwrap().unwrap().matches(entry)
    }

    #[test]
    fn repeated_keys_use_or_negated_terms_use_and() {
        let row = android("Request failed");
        assert!(matches("tag:other level:WARN tag:HTTP -tag:slow", &row));
        assert!(!matches("tag:other & tag:HTTP", &row));
        assert!(!matches("tag:Ok -tag:HTTP", &row));
        assert!(matches("tag:Ok | pid:1 & tid:2", &row));
        assert!(!matches("(tag:Ok | pid:1) & tid:2", &row));
        assert!(!matches("-(tag:ok | pid:1)", &row));
        assert!(!matches("level:ASSERT", &row));
    }

    #[test]
    fn literal_regex_and_exact_fields() {
        let row = android("请求超时 | HTTP 503");
        assert!(matches(r#"message:"请求超时 | HTTP" tag=:okhttp"#, &row));
        assert!(matches(
            r#"message~:"(http|network) \d+" pid:1234 tid:5678"#,
            &row
        ));
        assert!(!matches("tag=:ok", &row));
        assert!(!matches("pid:123", &row));
        assert!(matches("line:1234 -message:1234", &row));
        assert!(matches("is:crash", &android("FATAL EXCEPTION: main")));
        assert!(matches(
            "is:stacktrace",
            &android("  at app.Main.run(Main.java:9)")
        ));
        assert!(!matches("is:crash | is:stacktrace", &row));
    }

    #[test]
    fn hilog_domain_is_independent_of_tag() {
        let parser = LogParser::compile(
            &crate::parser::default_platforms(),
            "harmonyos",
            "shell hilog",
        )
        .unwrap();
        let (row, _) = parser.parse(
            "12-05 10:30:00.123 1234 5678 W A06666/demo/Network: timeout".into(),
            LogFormat::Unknown,
        );
        assert!(matches("domain:a06666 tag:network level:W", &row));
        assert!(!matches("tag:A06666", &row));
        assert!(!matches("domain:00001", &row));
    }

    #[test]
    fn malformed_and_excessive_queries_are_rejected() {
        assert!(Query::compile(" ").unwrap().is_none());
        for q in [
            "tag:",
            "tag~:[",
            "a |",
            "& a",
            "(",
            "a)",
            "level:bad",
            "foo:bar",
            "is:typo",
            "\"unclosed",
            &"(".repeat(200),
            &"a".repeat(4097),
        ] {
            assert!(Query::compile(q).is_err(), "{q}");
        }
    }

    #[test]
    fn flutter_mode_identifies_dart_frames_without_matching_random_text() {
        let row = android("User opened flutter settings");
        assert!(matches("framework:native", &row));
        assert!(!matches("framework:flutter", &row));
        for line in [
            "12-14 09:41:00.123 123 456 E flutter : #0      Api.load (package:demo/api.dart:31:7)",
            "12-14 09:41:00.123 123 456 I FlutterEngine: #1      _run (dart:async/zone.dart:9:2)",
        ] {
            let row = crate::parser::parse_line(line.into()).0;
            assert!(matches("framework:flutter is:stacktrace", &row));
            assert!(!matches("framework:native", &row));
        }
        assert!(matches(
            "is:crash",
            &android("Unhandled Exception: Bad state")
        ));
        assert!(Query::compile("framework:unknown").is_err());
    }

    #[test]
    fn ios_syslog_parses_levels_process_age_and_flutter() {
        let parser = crate::platform::Parser::compile(
            &crate::parser::default_platforms(),
            "ios",
            "--no-colors -x",
        )
        .unwrap();
        let parse = |line: &str| {
            parser
                .parse(line.into(), crate::model::LogFormat::Unknown)
                .0
        };
        let row = parse("Dec  9 15:42:00.123456 Runner(Flutter)[1023] <Notice>: flutter: #0 main (package:demo/main.dart:9:2)");
        assert!(matches(
            "pid:1023 process=:Runner tag:Flutter framework:flutter is:stacktrace level:info",
            &row
        ));
        let mut age = Query::compile("age:5s").unwrap().unwrap();
        age.bind(&Bindings {
            now: NaiveDate::from_ymd_opt(2026, 12, 9)
                .unwrap()
                .and_hms_opt(15, 42, 5),
            ..Default::default()
        });
        assert!(age.matches(&row));
        let fault = parse("Dec 9 15:42:00 My App[20] <Fault>: error");
        assert!(age.matches(&fault));
        assert!(matches(
            r#"process=:"My App" level:fatal framework:native"#,
            &fault
        ));
        for (label, mask) in [
            ("Info", LevelMask::I),
            ("Debug", LevelMask::D),
            ("Error", LevelMask::E),
            ("Warning", LevelMask::W),
        ] {
            assert_eq!(
                parse(&format!("Nov 26 08:09:02 app[3] <{label}>: example")).level,
                mask
            );
        }
    }

    #[test]
    fn flutter_sdk_accepts_android_prefix_plain_and_unparsed_lines() {
        let parser = crate::platform::Parser::compile(
            &crate::parser::default_platforms(),
            "sdk_flutter",
            "logs",
        )
        .unwrap();
        let parse = |line: &str| {
            parser
                .parse(line.into(), crate::model::LogFormat::Unknown)
                .0
        };
        assert!(matches(
            "tag:flutter pid:324 level:ERROR",
            &parse("E/flutter ( 324): failed")
        ));
        assert!(matches(
            "framework:flutter message:hello",
            &parse("flutter: hello")
        ));
        assert_eq!(parse("some other text").message(), "some other text");
    }

    #[test]
    fn package_and_process_follow_app_selection() {
        let mut q = Query::compile("package:mine process=:com.demo:worker package:other")
            .unwrap()
            .unwrap();
        let mut ctx = Bindings::default();
        let row = android("test");
        assert!(!q.matches(&row));
        ctx.mine = "com.demo".into();
        Arc::make_mut(&mut ctx.processes).insert("1234".into(), "com.demo:worker".into());
        q.bind(&ctx);
        assert!(q.matches(&row));
        let snapshot = q.clone();
        ctx.mine = "com.other".into();
        q.bind(&ctx);
        assert!(!q.matches(&row));
        assert!(snapshot.matches(&row));
    }

    #[test]
    fn age_handles_year_rollover_missing_times_and_units() {
        let now = NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 5)
            .unwrap();
        let mut q = Query::compile("age:10s").unwrap().unwrap();
        q.bind(&Bindings {
            now: Some(now),
            ..Default::default()
        });
        for (stamp, expected) in [
            ("12-31 23:59:55.000", true),
            ("12-31 23:59:54.999", false),
            ("01-01 00:00:06.000", false),
            ("none", false),
        ] {
            let row = crate::parser::parse_line(format!("{stamp} 11 22 I Net: ping")).0;
            assert_eq!(q.matches(&row), expected);
        }
        for invalid in ["age:1", "age:5x", "age:-1s", "age:0d", "age:分钟"] {
            assert!(Query::compile(invalid).is_err());
        }
    }

    // Explicit opt-in only. No saved files and no log content in test output.
    #[test]
    #[ignore = "requires connected Android and HarmonyOS devices"]
    fn connected_device_samples() {
        for (platform, command, bin, args) in [
            (
                "android",
                "logcat -v threadtime",
                "adb",
                vec!["logcat", "-v", "threadtime", "-t", "40"],
            ),
            (
                "harmonyos",
                "shell hilog",
                "hdc",
                vec!["shell", "hilog", "-z", "40"],
            ),
        ] {
            let output = std::process::Command::new(bin).args(args).output().unwrap();
            assert!(output.status.success());
            let parser =
                LogParser::compile(&crate::parser::default_platforms(), platform, command).unwrap();
            let q = Query::compile(r#"pid~:\d+ tid~:\d+ tag~:.+"#)
                .unwrap()
                .unwrap();
            let mut total = 0;
            let mut parsed = 0;
            for line in String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|l| !l.starts_with("---------"))
            {
                let (entry, _) = parser.parse(line.to_owned(), LogFormat::Unknown);
                total += 1;
                parsed += usize::from(q.matches(&entry));
            }
            println!("{platform} recognized {parsed} / {total}");
            assert!(parsed > 0);
        }
    }
}
