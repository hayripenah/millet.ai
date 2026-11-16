use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy)]
pub struct Palette {
    pub title: Color,
    pub subtitle: Color,
    pub status: Color,
    pub command: Color,
    pub flag: Color,
    pub value: Color,
    pub text: Color,
    pub menu_desc: Color,
    pub user: Color,
    pub reply: Color,
    pub agent: Color,
    pub system: Color,
    pub prompt: Color,
    pub cursor: Color,
    pub hint: Color,
    pub plan_ready: Color,
    pub plan_run: Color,
    pub border: Color,
    pub input_border: Color,
}

impl Palette {
    pub const DEFAULT: Self = Self {
        title: Color::Rgb(110, 231, 183),
        subtitle: Color::Rgb(148, 163, 184),
        status: Color::Rgb(100, 116, 139),
        command: Color::Rgb(125, 211, 252),
        flag: Color::Rgb(251, 191, 36),
        value: Color::Rgb(167, 139, 250),
        text: Color::Rgb(248, 250, 252),
        menu_desc: Color::Rgb(203, 213, 225),
        user: Color::Rgb(125, 211, 252),
        reply: Color::Rgb(226, 232, 240),
        agent: Color::Rgb(148, 163, 184),
        system: Color::Rgb(100, 116, 139),
        prompt: Color::Rgb(52, 211, 153),
        cursor: Color::Rgb(167, 139, 250),
        hint: Color::Rgb(100, 116, 139),
        plan_ready: Color::Rgb(251, 191, 36),
        plan_run: Color::Rgb(52, 211, 153),
        border: Color::Rgb(51, 65, 85),
        input_border: Color::Rgb(129, 140, 248),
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

    pub fn title(&self) -> Style {
        Style::default()
            .fg(self.palette.title)
            .add_modifier(Modifier::BOLD)
    }

    pub fn subtitle(&self) -> Style {
        Style::default().fg(self.palette.subtitle)
    }

    pub fn status(&self) -> Style {
        Style::default().fg(self.palette.status)
    }

    pub fn command(&self) -> Style {
        Style::default()
            .fg(self.palette.command)
            .add_modifier(Modifier::BOLD)
    }

    pub fn flag(&self) -> Style {
        Style::default().fg(self.palette.flag)
    }

    pub fn value(&self) -> Style {
        Style::default().fg(self.palette.value)
    }

    pub fn text(&self) -> Style {
        Style::default().fg(self.palette.text)
    }

    pub fn menu_desc(&self) -> Style {
        Style::default().fg(self.palette.menu_desc)
    }

    pub fn user(&self) -> Style {
        Style::default()
            .fg(self.palette.user)
            .add_modifier(Modifier::BOLD)
    }

    pub fn reply(&self) -> Style {
        Style::default().fg(self.palette.reply)
    }

    pub fn agent(&self) -> Style {
        Style::default().fg(self.palette.agent)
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

    pub fn input_border(&self) -> Style {
        Style::default().fg(self.palette.input_border)
    }
}
