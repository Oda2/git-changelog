use std::io::IsTerminal;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub color: bool,
    pub quiet: bool,
}

impl Ui {
    pub fn new(mode: ColorMode, quiet: bool) -> Self {
        let color = match mode {
            ColorMode::Always => true,
            ColorMode::Never => false,
            ColorMode::Auto => {
                std::io::stderr().is_terminal()
                    && std::env::var_os("NO_COLOR").is_none()
                    && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true)
            }
        };
        Self { color, quiet }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
    pub fn bold(&self, t: &str) -> String { self.paint("1", t) }
    pub fn dim(&self, t: &str) -> String { self.paint("2", t) }
    pub fn accent(&self, t: &str) -> String { self.paint("36", t) }
    pub fn good(&self, t: &str) -> String { self.paint("32", t) }
    pub fn warn(&self, t: &str) -> String { self.paint("33", t) }
    pub fn bad(&self, t: &str) -> String { self.paint("31", t) }

    pub fn header(&self, subtitle: &str) {
        if self.quiet { return; }
        eprintln!();
        eprintln!("  {} {}", self.accent("╭─"), self.bold("git-changelog"));
        eprintln!("  {} {}", self.accent("│"), self.dim(subtitle));
        eprintln!("  {}", self.accent("╰─"));
    }
    pub fn step(&self, text: &str) {
        if !self.quiet { eprintln!("  {} {text}", self.accent("›")); }
    }
    pub fn ok(&self, text: &str) {
        if !self.quiet { eprintln!("  {} {text}", self.good("✔")); }
    }
    pub fn warning(&self, text: &str) {
        if !self.quiet { eprintln!("  {} {text}", self.warn("⚠")); }
    }
    pub fn field(&self, label: &str, value: &str) {
        if !self.quiet {
            eprintln!("  {:<14} {}", self.dim(label), value);
        }
    }
    pub fn section(&self, text: &str) {
        if !self.quiet {
            eprintln!();
            eprintln!("  {}", self.bold(text));
        }
    }
}
