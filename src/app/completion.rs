use super::*;

fn candidates(input: &str, model: &Model, bindings: &crate::query::Bindings) -> Vec<String> {
    let part = input
        .rsplit(|c: char| c.is_whitespace() || "(&|".contains(c))
        .next()
        .unwrap_or("");
    let word = part.trim_start_matches('-');
    let neg = &part[..part.len() - word.len()];
    let (key, fragment) = word.split_once(':').unwrap_or(("", word));
    let lower = fragment.to_lowercase();
    let mut options = Vec::new();
    let mut add = |s: &str| {
        if options.len() < 64
            && s.len() <= 180
            && !s.is_empty()
            && s.to_lowercase().starts_with(&lower)
        {
            let item = if key.is_empty() {
                format!("{neg}{s}")
            } else if s.contains(|c: char| c.is_whitespace() || "()&|\"".contains(c)) {
                format!("{neg}{key}:\"{}\"", s.replace('"', "\\\""))
            } else {
                format!("{neg}{key}:{s}")
            };
            options.push(item);
        }
    };
    match key {
        "" => [
            "package:",
            "tag:",
            "level:",
            "message:",
            "process:",
            "age:",
            "is:",
            "pid:",
            "tid:",
            "domain:",
            "line:",
            "uid:",
            "framework:",
        ]
        .into_iter()
        .for_each(add),
        "framework" => ["flutter", "native"].into_iter().for_each(add),
        "level" => ["VERBOSE", "DEBUG", "INFO", "WARN", "ERROR", "ASSERT"]
            .into_iter()
            .for_each(add),
        "is" => ["crash", "stacktrace"].into_iter().for_each(add),
        "age" => ["10s", "30s", "1m", "5m", "15m", "1h", "1d"]
            .into_iter()
            .for_each(add),
        "tag" | "pid" | "tid" => {
            let counts = match key {
                "tag" => &model.tag_counts,
                "pid" => &model.pid_counts,
                _ => &model.tid_counts,
            };
            for name in counts.keys().take(4096) {
                add(name);
            }
        }
        "domain" => {
            for e in model.entries.iter().rev().take(512) {
                add(e.field("domain"));
            }
        }
        "process" | "package" | "bundle" => {
            if key != "process" {
                add("mine");
            } else {
                for e in model.entries.iter().rev().take(512) {
                    add(e.field("process"));
                }
            }
            for n in bindings.processes.values().take(4096) {
                add(if key == "process" {
                    n
                } else {
                    n.split(':').next().unwrap_or(n)
                });
            }
        }
        _ => {}
    }
    options.sort();
    options.dedup();
    if let Some(i) = options.iter().position(|s| s.ends_with(":mine")) {
        options.swap(0, i);
    }
    options.truncate(8);
    options
}

impl App {
    pub(super) fn complete_query(&mut self, ui: &mut egui::Ui) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.completion = false;
            return;
        }
        let suggestions = candidates(
            &self.ui.query_text,
            &self.model.read_recover(),
            &self.ui.bindings,
        );
        if suggestions.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for text in suggestions {
                if ui.small_button(&text).clicked() {
                    let q = &mut self.ui.query_text;
                    let len = q
                        .rsplit(|c: char| c.is_whitespace() || "(&|".contains(c))
                        .next()
                        .unwrap_or("")
                        .len();
                    q.truncate(q.len() - len);
                    q.push_str(&text);
                    self.completion = text.ends_with(':');
                    let id = self.id("logcat_query");
                    ui.memory_mut(|m| m.request_focus(id));
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(
                                egui::text::CCursor::new(self.ui.query_text.chars().count()),
                            )));
                        state.store(ui.ctx(), id);
                    }
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completes_keys_and_quoted_tag_with_negation() {
        let mut m = Model::default();
        m.tag_counts.insert("My Tag".into(), 2);
        assert_eq!(
            candidates("level:WARN -tag:my", &m, &Default::default()),
            ["-tag:\"My Tag\""]
        );
        assert_eq!(candidates("(pack", &m, &Default::default()), ["package:"]);
        assert!(
            candidates("package:", &m, &Default::default()).contains(&"package:mine".to_owned())
        );
    }
}
