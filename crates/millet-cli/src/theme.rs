use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy)]
pub struct Palette {
    pub brand_fg: Color,
    pub brand_bg: Color,
    pub user: Color,
    pub agent: Color,
    pub reply: Color,
    pub system: Color,
    pub prompt: Color,
    pub cursor: Color,
    pub hint: Color,
    pub plan_ready: Color,
    pub plan_run: Color,
    pub border: Color,
}

impl Palette {
    pub const DEFAULT: Self = Self {
        brand_fg: Color::Rgb(16, 24, 32),
        brand_bg: Color::Rgb(110, 231, 183),
        user: Color::Rgb(125, 211, 252),
        agent: Color::Rgb(148, 163, 184),
        reply: Color::Rgb(226, 232, 240),
        system: Color::Rgb(100, 116, 139),
        prompt: Color::Rgb(52, 211, 153),
        cursor: Color::Rgb(148, 163, 184),
        hint: Color::Rgb(100, 116, 139),
        plan_ready: Color::Rgb(251, 191, 36),
        plan_run: Color::Rgb(52, 211, 153),
        border: Color::Rgb(71, 85, 105),
    };
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub palette: Palette,
}

impl Theme {
    pub fn default_theme() -> Self {
        Self {
            palette: Palette::DEFAULT,
        }
    }

    pub fn brand(&self) -> Style {
        Style::default()
            .fg(self.palette.brand_fg)
            .bg(self.palette.brand_bg)
            .add_modifier(Modifier::BOLD)
    }

    pub fn user(&self) -> Style {
        Style::default()
            .fg(self.palette.user)
            .add_modifier(Modifier::BOLD)
    }

    pub fn agent(&self) -> Style {
        Style::default().fg(self.palette.agent)
    }

    pub fn reply(&self) -> Style {
        Style::default().fg(self.palette.reply)
    }

    pub fn system(&self) -> Style {
        Style::default()
            .fg(self.palette.system)
            .add_modifier(Modifier::ITALIC)
    }

    pub fn prompt(&self) -> Style {
        Style::default()
            .fg(self.palette.prompt)
            .add_modifier(Modifier::BOLD)
    }

    pub fn cursor(&self) -> Style {
        Style::default().fg(self.palette.cursor)
    }

    pub fn hint(&self) -> Style {
        Style::default().fg(self.palette.hint)
    }

    pub fn plan_title(&self, pending: bool, executing: bool) -> Style {
        let color = if executing {
            self.palette.plan_run
        } else if pending {
            self.palette.plan_ready
        } else {
            self.palette.border
        };
        Style::default().fg(color).add_modifier(Modifier::BOLD)
    }

    pub fn border(&self) -> Style {
        Style::default().fg(self.palette.border)
    }
}
