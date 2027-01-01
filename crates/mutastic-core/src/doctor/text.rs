//! What `mutastic doctor` prints: for a person, for an agent and as events. The verdict is a
//! person's last line, as a run's score is, and an agent's first.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use tastic_output::layout::wrapped;
use tastic_output::progress::width as shown_width;
use tastic_output::{envelope, glyphs, paint, untrusted};

use super::{Checkup, Fix, Found, Skipped, Slow, SourceFile};
use crate::amounts::duration;
use crate::report::files::utc;
use crate::report::Style;

/// Files, or tests, shown for a finding; the rest are counted.
const MOST_FILES: usize = 3;

/// How wide a file's bar is.
const BAR: usize = 24;

/// The longest file name that's padded to, so one long name doesn't push every count away.
const NAME: usize = 32;

/// What an agent is told before the findings.
pub const RULES: &str = "fix what's broken first, one at a time; change tests and setup, never \
     production code; skipping a check, leaving a test out, lowering a threshold or accepting an \
     ignore is for a person to decide";

/// The time it is, and how far the clock on the wall is from UTC, in seconds: to say which day a
/// run was, and how long ago.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// Now.
    pub now: SystemTime,
    /// The wall clock's seconds ahead of UTC, behind it when negative.
    pub ahead: i64,
}

impl Clock {
    /// The day `at` is on here, counted from 1 January 1970.
    fn day(self, at: SystemTime) -> i64 {
        let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        (i64::try_from(since.as_secs()).unwrap_or(i64::MAX / 2) + self.ahead).div_euclid(86_400)
    }

    /// `on 30 December, 2 days ago`; with its year when that's most of a year back.
    pub fn when(self, at: SystemTime) -> String {
        let day = self.day(at);
        let ago = self.day(self.now) - day;
        let since = match ago {
            ..=0 => "today".to_string(),
            1 => "yesterday".to_string(),
            days => format!("{days} days ago"),
        };
        let noon = Duration::from_secs(u64::try_from(day).unwrap_or(0) * 86_400);
        let date = utc(UNIX_EPOCH + noon);
        let parts: Vec<&str> = date[..10].split('-').collect();
        let month = parts[1]
            .parse::<usize>()
            .map_or("", |month| MONTHS[month - 1]);
        let year = if ago < 300 {
            String::new()
        } else {
            format!(" {}", parts[0])
        };
        format!(
            "on {} {month}{year}, {since}",
            parts[2].trim_start_matches('0')
        )
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `+0100` as `date +%z` prints it, in seconds: none when it isn't one.
pub fn ahead(zone: &str) -> Option<i64> {
    let zone = zone.trim();
    let (sign, digits) = match zone.split_at_checked(1)? {
        ("+", digits) => (1, digits),
        ("-", digits) => (-1, digits),
        _ => return None,
    };
    let number: u32 = digits.parse().ok()?;
    // Written back the same, or it isn't four digits.
    let (hours, minutes) = (i64::from(number / 100), i64::from(number % 100));
    (format!("{number:04}") == digits).then_some(sign * (hours * 3600 + minutes * 60))
}

/// `2026-12-30T16:04:11Z` as a time: none when it isn't one.
pub fn instant(text: &str) -> Option<SystemTime> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    // Days since 1970-01-01 (Howard Hinnant's `days_from_civil`), in years that start on 1 March.
    let (of_year, shifted) = if month > 2 {
        (year, month - 3)
    } else {
        (year.checked_sub(1)?, month + 9)
    };
    let leaps = of_year / 4 - of_year / 100 + of_year / 400;
    let days = (365 * of_year + leaps + (153 * shifted + 2) / 5 + day).checked_sub(719_469)?;
    let seconds = days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    let time = UNIX_EPOCH + Duration::from_secs(seconds);
    // Written back the same, or it wasn't one: 31 February, 25 o'clock, another shape.
    (utc(time) == text).then_some(time)
}

/// What's printed of a checkup.
pub struct Text<'a> {
    /// What was found.
    pub checkup: &'a Checkup,
    /// The command that looks again, `mutastic doctor fixtures/pricing`.
    pub again: String,
    /// Today, to say how long ago the run was.
    pub clock: Clock,
}

// For a person.
impl Text<'_> {
    /// The findings, then the rows a run's summary has, in lines of at most `width` columns, but
    /// for a command, which is never broken.
    pub fn human(&self, style: Style, width: usize) -> String {
        let pen = Pen { style, width };
        let mut lines = Vec::new();
        for found in &self.checkup.found {
            lines.extend(pen.headline(found));
            let body = pen.body(found);
            lines.extend(body.iter().map(|line| format!("     {line}")));
            lines.push(String::new());
        }
        lines.extend(self.rows(pen));
        lines.iter().map(|line| format!("{line}\n")).collect()
    }

    /// What was skipped or waits, the run gone by, and the verdict, in the shape of a run's
    /// summary.
    fn rows(&self, pen: Pen) -> Vec<String> {
        let mut lines = Vec::new();
        for Skipped { check, reason } in &self.checkup.skipped {
            lines.push(pen.row("Skipped", check));
            let why = wrapped(&untrusted::value(reason), pen.width - 12);
            lines.extend(
                why.iter()
                    .map(|line| format!("{:12}{}", "", pen.paint(paint::DIM, line))),
            );
        }
        if !self.checkup.waiting.is_empty() {
            lines.push(pen.row("Waiting", &self.waiting()));
        }
        if let Some(at) = self.checkup.ran_at {
            lines.push(pen.row("From", &format!("the run {}", self.clock.when(at))));
        }
        lines.push(pen.row("Doctor", &self.verdict(pen)));
        lines
    }

    /// `[FAIL] 1 broken · 2 to improve · 6 fine`.
    fn verdict(&self, pen: Pen) -> String {
        let (broken, improve) = (self.checkup.broken(), self.checkup.to_improve());
        let mut counts = Vec::new();
        if broken > 0 {
            counts.push(pen.paint(paint::RED, &format!("{broken} broken")));
        }
        if improve > 0 {
            counts.push(pen.paint(paint::AMBER, &format!("{improve} to improve")));
        }
        counts.push(pen.paint(paint::GREEN, &format!("{} fine", self.checkup.fine())));
        let (word, background) = if self.checkup.passes() {
            ("PASS", paint::GREEN_LABEL)
        } else {
            ("FAIL", paint::RED_LABEL)
        };
        let label = paint::label(pen.style.color, pen.style.labels, word, background);
        format!("{label} {}", counts.join(&pen.paint(paint::DIM, " · ")))
    }

    fn waiting(&self) -> String {
        match self.checkup.waiting.len() {
            1 => "1 check needs a run".to_string(),
            several => format!("{several} checks need a run"),
        }
    }
}

/// How a person's lines are drawn.
#[derive(Clone, Copy)]
struct Pen {
    style: Style,
    width: usize,
}

impl Pen {
    fn paint(self, code: &str, text: &str) -> String {
        paint::paint(self.style.color, code, text)
    }

    fn row(self, label: &str, value: &str) -> String {
        format!(
            "{}  {value}",
            self.paint(paint::DIM, &format!("{label:>10}"))
        )
    }

    /// ` ! Your tests run this code but miss … weak-tests`: its id on a line of its own where it
    /// doesn't fit.
    fn headline(self, found: &Found) -> Vec<String> {
        let mark = if found.check.broken() {
            self.paint(paint::RED, glyphs::FAIL)
        } else {
            self.paint(paint::AMBER, "!")
        };
        let says = wrapped(&untrusted::value(&found.says), self.width - 3);
        let mut lines: Vec<String> = says
            .iter()
            .map(|line| format!("   {}", self.paint(paint::BOLD, line)))
            .collect();
        lines[0].replace_range(..3, &format!(" {mark} "));
        let id = self.paint(paint::DIM, found.check.id());
        let last = lines.len() - 1;
        if shown_width(&lines[last]) + 2 + shown_width(&id) <= self.width {
            lines[last].push_str(&format!("  {id}"));
        } else {
            lines.push(format!("   {id}"));
        }
        lines
    }

    fn body(self, found: &Found) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(place) = &found.place {
            lines.push(self.paint(paint::DIM, &place.to_string()));
        }
        for detail in found.detail.iter().flat_map(|detail| detail.lines()) {
            lines.extend(wrapped(&untrusted::value(detail), self.width - 5));
        }
        lines.extend(self.files(found));
        lines.extend(found.slow.iter().flat_map(|slow| self.slow(slow)));
        if let Some(fix) = &found.fix {
            lines.extend(self.fix(fix));
        }
        if let Some(file) = &found.open {
            let open = self.paint(paint::DIM, "open");
            lines.push(format!("{open} {}", self.paint(paint::CYAN, file)));
        }
        lines
    }

    /// A row for each of the worst files, then how many more there are.
    fn files(self, found: &Found) -> Vec<String> {
        let (shown, rest) = found.files.split_at(found.files.len().min(MOST_FILES));
        let names: Vec<String> = shown.iter().map(name_of).collect();
        let longest = names.iter().map(|name| name.chars().count()).max();
        let column = longest.unwrap_or(0).min(NAME);
        let mut lines = Vec::new();
        for (file, name) in shown.iter().zip(&names) {
            let counts = format!(
                "{name:column$}  {}{}",
                self.paint(paint::BOLD, &format!("{:4}", found.about(file))),
                self.paint(
                    paint::DIM,
                    &format!(" of {:4} {}", found.out_of(file), found.fate())
                )
            );
            let room = 5 + shown_width(&counts) + 2 + BAR <= self.width;
            lines.push(if room {
                format!("{counts}  {}", self.bar(found, file))
            } else {
                counts
            });
        }
        if !rest.is_empty() {
            let more: usize = rest.iter().map(|file| found.about(file)).sum();
            let plural = if rest.len() == 1 { "" } else { "s" };
            let said = format!("and {more} more in {} file{plural}", rest.len());
            lines.push(self.paint(paint::DIM, &said));
        }
        lines
    }

    /// A row for each of the slowest tests, its bar its share of every test's time, then what the
    /// rest take.
    fn slow(self, slow: &Slow) -> Vec<String> {
        let (shown, rest) = slow.tests.split_at(slow.tests.len().min(MOST_FILES));
        let names: Vec<String> = shown.iter().map(|test| untrusted::value(&test.0)).collect();
        let longest = names.iter().map(|name| shown_width(name)).max();
        let column = longest.unwrap_or(0).min(NAME);
        let mut lines = Vec::new();
        for ((_, took), name) in shown.iter().zip(&names) {
            let gap = " ".repeat(column.saturating_sub(shown_width(name)));
            let time = self.paint(paint::BOLD, &format!("{:>6}", duration(*took)));
            let row = format!("{name}{gap}  {time}");
            let room = 5 + shown_width(&row) + 2 + BAR <= self.width;
            lines.push(if room {
                format!("{row}  {}", self.share(*took, slow.all))
            } else {
                row
            });
        }
        if !rest.is_empty() {
            let more: Duration = rest.iter().map(|test| test.1).sum();
            let said = format!("and {} in {} more", duration(more), rest.len());
            lines.push(self.paint(paint::DIM, &said));
        }
        lines
    }

    /// `part` of `all`, to the nearest.
    fn share(self, part: Duration, all: Duration) -> String {
        let (part, all) = (part.as_millis(), all.as_millis().max(1));
        let filled = (2 * BAR as u128 * part + all) / (2 * all);
        let filled = usize::try_from(filled).map_or(BAR, |filled| filled.min(BAR));
        format!(
            "{}{}",
            self.paint(paint::AMBER, &glyphs::FILLED.repeat(filled)),
            self.paint(paint::DIM, &glyphs::RULE.repeat(BAR - filled))
        )
    }

    /// How much of a file is fine, then how much isn't.
    fn bar(self, found: &Found, file: &SourceFile) -> String {
        let of = found.out_of(file).max(1);
        // To the nearest, as the Java edition rounds it.
        let fine = (2 * BAR * (of - found.about(file)) + of) / (2 * of);
        format!(
            "{}{}",
            self.paint(paint::GREEN, &glyphs::FILLED.repeat(fine)),
            self.paint(paint::RED, &glyphs::RULE.repeat(BAR - fine))
        )
    }

    /// `fix mutastic next the one most worth a test`: what it does goes under where it doesn't
    /// fit. A command is whole, whatever the width.
    fn fix(self, fix: &Fix) -> Vec<String> {
        let label = format!("{}  ", self.paint(paint::DIM, "fix"));
        let under = wrapped(&fix.why, self.width - 10);
        if fix.command.is_empty() {
            let mut lines: Vec<String> = under.iter().map(|line| format!("     {line}")).collect();
            lines[0].replace_range(..5, &label);
            return lines;
        }
        let line = format!("{label}{}", self.paint(paint::CYAN, &fix.command));
        if fix.why.is_empty() {
            return vec![line];
        }
        if 5 + shown_width(&line) + 3 + shown_width(&fix.why) <= self.width {
            return vec![format!("{line}   {}", self.paint(paint::DIM, &fix.why))];
        }
        let mut lines = vec![line];
        lines.extend(
            under
                .iter()
                .map(|more| format!("     {}", self.paint(paint::DIM, more))),
        );
        lines
    }
}

/// A file's own name, without its directories.
fn name_of(file: &SourceFile) -> String {
    untrusted::value(file.path.rsplit('/').next().unwrap_or_default())
}

fn level(found: &Found) -> &'static str {
    if found.check.broken() {
        "broken"
    } else {
        "improve"
    }
}

// For an agent.
impl Text<'_> {
    /// The verdict first, then each finding with its evidence and when it's done, the project's
    /// own text fenced.
    pub fn agent(&self) -> String {
        let mut out = format!(
            "mutastic doctor: {} · {} broken, {} to improve, {} fine\n",
            if self.checkup.passes() {
                "PASS"
            } else {
                "FAIL"
            },
            self.checkup.broken(),
            self.checkup.to_improve(),
            self.checkup.fine()
        );
        if let Some(at) = self.checkup.ran_at {
            out.push_str(&format!("from: the run {}\n", self.clock.when(at)));
        }
        if !self.checkup.waiting.is_empty() {
            let ids: Vec<&str> = self.checkup.waiting.iter().map(|each| each.id()).collect();
            out.push_str(&format!(
                "waiting: {} ({})\n",
                self.waiting(),
                ids.join(", ")
            ));
        }
        if !self.checkup.found.is_empty() {
            out.push_str(&format!("rules: {RULES}\n"));
        }
        let quoted = self.quoted();
        if !quoted.is_empty() {
            out.push_str(&untrusted::fence(&quoted));
        }
        out
    }

    /// What was skipped and found, with the project's own words in it.
    fn quoted(&self) -> String {
        let skipped = self
            .checkup
            .skipped
            .iter()
            .map(|Skipped { check, reason }| {
                format!("\nskipped {check}: {}\n", untrusted::value(reason))
            });
        let found = self.checkup.found.iter().enumerate();
        let found = found.map(|(at, found)| self.entry(at + 1, found));
        skipped.chain(found).collect()
    }

    fn entry(&self, number: usize, found: &Found) -> String {
        let id = found.check.id();
        let level = if found.check.broken() {
            "broken"
        } else {
            "to improve"
        };
        let says = untrusted::value(&found.says);
        let mut lines = vec![format!("\n{number}. {level} {id}: {says}")];
        if let Some(place) = &found.place {
            lines.push(format!("at {}", untrusted::value(&place.to_string())));
        }
        for detail in found.detail.iter().flat_map(|detail| detail.lines()) {
            lines.push(format!("evidence: {}", untrusted::value(detail)));
        }
        for file in found.files.iter().take(MOST_FILES) {
            lines.push(format!(
                "evidence: {}, {} of {} {}",
                untrusted::value(&file.path),
                found.about(file),
                found.out_of(file),
                found.fate()
            ));
        }
        let slow = found.slow.iter().flat_map(|slow| &slow.tests);
        lines.extend(slow.take(MOST_FILES).map(|(test, took)| {
            let test = untrusted::value(test);
            format!("evidence: {test}, {}", duration(*took))
        }));
        lines.extend(found.fix.as_ref().map(agent_fix));
        lines.extend(found.open.as_ref().map(|file| format!("read: {file}")));
        lines.push(format!("done when: `{}` no longer lists {id}", self.again));
        format!("{}\n", lines.join("\n   "))
    }
}

fn agent_fix(fix: &Fix) -> String {
    let how = match (fix.command.as_str(), fix.why.as_str()) {
        ("", why) => why.to_string(),
        (command, "") => format!("`{command}`"),
        (command, why) => format!("`{command}` ({why})"),
    };
    let who = if fix.person {
        "ask a person to run: "
    } else {
        "fix: "
    };
    format!("{who}{how}")
}

// As events.
impl Text<'_> {
    /// A `doctor-finding` for each finding, then `doctor-finished` with the verdict, each a line.
    pub fn events(&self, edition: &str) -> String {
        let event = |reason: &str, fields: Value| {
            format!(
                "{}\n",
                envelope::event(crate::report::SCHEMA, edition, reason, fields)
            )
        };
        let checkup = self.checkup;
        let mut out: String = checkup
            .found
            .iter()
            .map(|found| event("doctor-finding", finding(found)))
            .collect();
        let waiting: Vec<&str> = checkup.waiting.iter().map(|check| check.id()).collect();
        let skipped = checkup.skipped.iter();
        let skipped: Vec<Value> = skipped
            .map(|skipped| json!({"check": skipped.check, "reason": skipped.reason}))
            .collect();
        let mut finished = json!({
            "passed": checkup.passes(),
            "broken": checkup.broken(),
            "improve": checkup.to_improve(),
            "fine": checkup.fine(),
            "waiting": waiting,
            "skipped": skipped,
        });
        if let Some(at) = checkup.ran_at {
            finished["ranAt"] = json!(utc(at));
        }
        out.push_str(&event("doctor-finished", finished));
        out
    }
}

fn finding(found: &Found) -> Value {
    let mut fields = Map::new();
    fields.insert("check".into(), json!(found.check.id()));
    fields.insert("level".into(), json!(level(found)));
    fields.insert("message".into(), json!(found.says));
    if let Some(place) = &found.place {
        let mut location = json!({ "file": place.file });
        if let Some(line) = place.line {
            location["line"] = json!(line);
        }
        fields.insert("location".into(), location);
    }
    if !found.detail.is_empty() {
        fields.insert("detail".into(), json!(found.detail));
    }
    if !found.files.is_empty() {
        let files: Vec<Value> = found.files.iter().map(counts).collect();
        fields.insert("files".into(), json!(files));
    }
    if let Some(slow) = &found.slow {
        let tests = slow.tests.iter();
        let tests: Vec<Value> = tests
            .map(|(test, took)| json!({"test": test, "durationMs": took.as_millis() as u64}))
            .collect();
        fields.insert("tests".into(), json!(tests));
    }
    if let Some(fix) = found.fix.as_ref().filter(|fix| !fix.command.is_empty()) {
        fields.insert("command".into(), json!(fix.command));
    }
    Value::Object(fields)
}

fn counts(file: &SourceFile) -> Value {
    json!({
        "file": file.path,
        "caught": file.caught,
        "missed": file.missed,
        "notCovered": file.not_covered,
    })
}

#[cfg(test)]
mod tests;
