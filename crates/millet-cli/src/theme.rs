use ratatui::style::{Color, Modifier, Style};

/// Palette: gray/black base; lilac brand; green active modules; accents for `/` and `--`.
#[derive(Clone, Copy)]
pub struct Palette {
    pub title: Color,
    pub module: Color,
    pub subtitle: Color,
    pub status: Color,
    pub command: Color,
    pub flag: Color,
    pub value: Color,
    pub text: Color,
    pub menu_desc: Color,
    pub user: Color,
    pub user_box: Color,
    pub reply: Color,
    pub agent: Color,
    pub system: Color,
    pub prompt: Color,
    pub cursor: Color,
    pub cursor_blur: Color,
    pub hint: Color,
    pub plan_ready: Color,
    pub plan_run: Color,
    pub border: Color,
    pub input_border: Color,
    pub section: Color,
}

impl Palette {
    pub const DEFAULT: Self = Self {
        // Brand: lilac; active module: bright green
        title: Color::Rgb(196, 167, 231),
        module: Color::Rgb(74, 222, 128),
        // Semantic accents
        command: Color::Rgb(125, 211, 252),
        flag: Color::Rgb(251, 191, 36),
        value: Color::Rgb(186, 186, 186),
        // Grayscale chrome
        subtitle: Color::Rgb(148, 163, 184),
        status: Color::Rgb(100, 116, 139),
        text: Color::Rgb(226, 232, 240),
        menu_desc: Color::Rgb(160, 160, 160),
        user: Color::Rgb(150, 150, 150),
        user_box: Color::Rgb(70, 70, 70),
        reply: Color::Rgb(210, 210, 210),
        agent: Color::Rgb(140, 140, 140),
        system: Color::Rgb(110, 110, 110),
        prompt: Color::Rgb(180, 180, 180),
        cursor: Color::Rgb(230, 230, 230),
        cursor_blur: Color::Rgb(80, 80, 80),
        hint: Color::Rgb(100, 100, 100),
        plan_ready: Color::Rgb(160, 160, 160),
        plan_run: Color::Rgb(180, 180, 180),
        border: Color::Rgb(55, 55, 55),
        input_border: Color::Rgb(90, 90, 90),
        section: Color::Rgb(170, 170, 170),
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

    pub fn module(&self) -> Style {
        Style::default()
            .fg(self.palette.module)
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
        Style::default().fg(self.palette.user)
    }

    pub fn user_box(&self) -> Style {
        Style::default().fg(self.palette.user_box)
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

    pub fn cursor_blur(&self) -> Style {
        Style::default().fg(self.palette.cursor_blur)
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

    pub fn section(&self) -> Style {
        Style::default()
            .fg(self.palette.section)
            .add_modifier(Modifier::BOLD)
    }
}
