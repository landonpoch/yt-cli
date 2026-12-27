use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use crate::ui::theme;

/// Where the popup goes.
pub fn popup_area(area: Rect) -> Rect {
    let width = 36.min(area.width);
    let height = 6.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// `downloads`: how many are running, which quitting stops.
pub fn render(frame: &mut Frame, area: Rect, downloads: usize) {
    let popup = popup_area(area);
    frame.render_widget(Clear, popup);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled("Quit yt-cli?", theme::title())),
        match downloads {
            0 => Line::from(""),
            1 => Line::styled("A download will stop.", theme::muted()),
            n => Line::styled(format!("{n} downloads will stop."), theme::muted()),
        },
        Line::from(
            [theme::hint("enter", "quit"), theme::hint("esc", "stay")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        ),
    ];
    frame.render_widget(
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .style(Style::default().bg(theme::SURFACE))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme::ACCENT))
                    .style(Style::default().bg(theme::SURFACE)),
            ),
        popup,
    );
}
