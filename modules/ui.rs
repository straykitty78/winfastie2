use super::{
    core::{
        Category, Package, PackageSource, SelectionMode, Settings, SystemInfo,
        KEYMAP_SELECTION_KEY,
    },
    plan::{build_plan, Action},
};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode},
    execute, queue,
    style::{
        Attribute, Color, Print, ResetColor, SetAttribute, SetBackgroundColor,
        SetForegroundColor,
    },
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Write},
    process::Command,
};

// THEME: change these RGB values to adjust the black, purple, and text colors.
const BLACK: Color = Color::Rgb { r: 7, g: 6, b: 12 };
const PANEL: Color = Color::Rgb { r: 17, g: 12, b: 25 };
const PURPLE: Color = Color::Rgb { r: 78, g: 43, b: 112 };
const PURPLE_LIGHT: Color = Color::Rgb { r: 180, g: 133, b: 230 };
const TEXT: Color = Color::Rgb { r: 231, g: 223, b: 241 };
const MUTED: Color = Color::Rgb { r: 157, g: 145, b: 170 };
const MIN_WIDTH: u16 = 72;
const MIN_HEIGHT: u16 = 22;

// BRAND: edit these five lines to change the large ASCII heading.
const LOGO: [&str; 5] = [
    " ██████  ████████ ██████   █████  ██    ██ ██   ██ ██ ████████ ████████ ██    ██ ███████  █████",
    "██          ██    ██   ██ ██   ██  ██  ██  ██  ██  ██    ██       ██     ██  ██       ██ ██   ██",
    " █████      ██    ██████  ███████   ████   █████   ██    ██       ██      ████       ██   █████",
    "     ██     ██    ██   ██ ██   ██    ██    ██  ██  ██    ██       ██       ██       ██   ██   ██",
    "██████      ██    ██   ██ ██   ██    ██    ██   ██ ██    ██       ██       ██       ██    █████",
];

struct TerminalGuard {
    stdout: io::Stdout,
}

impl TerminalGuard {
    fn new() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(error) = execute!(stdout, EnterAlternateScreen, Hide) {
            let _ = terminal::disable_raw_mode();
            return Err(error);
        }
        Ok(Self { stdout })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(self.stdout, Show, LeaveAlternateScreen, ResetColor);
    }
}

pub fn run_wizard(
    settings: &Settings,
    info: &SystemInfo,
    dry_run: bool,
) -> io::Result<Option<HashMap<String, Vec<String>>>> {
    let keymap_category = keymap_category()?;
    let steps: Vec<&Category> = settings
        .categories
        .iter()
        .filter(|category| !category.packages.is_empty())
        .chain(std::iter::once(&keymap_category))
        .collect();
    let mut selected: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut position = 0usize;
    let mut cursor = 0usize;
    let mut keymap_filter = String::new();
    let mut terminal = TerminalGuard::new()?;

    loop {
        render_wizard(
            &mut terminal.stdout,
            settings,
            info,
            dry_run,
            &steps,
            &selected,
            position,
            cursor,
            &keymap_filter,
        )?;

        if let Event::Key(key) = event::read()? {
            let review_position = steps.len() + 1;
            // NAVIGATION: map keys to screen actions here.
            match key.code {
                KeyCode::Esc => return Ok(None),
                KeyCode::Char(character) if position > 0
                    && position <= steps.len()
                    && steps[position - 1].key == KEYMAP_SELECTION_KEY =>
                {
                    if !character.is_control() && character != ' ' {
                        keymap_filter.push(character);
                        cursor = 0;
                    }
                }
                KeyCode::Char('q') if position == 0
                    || position > steps.len()
                    || steps[position - 1].key != KEYMAP_SELECTION_KEY =>
                {
                    return Ok(None)
                }
                KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    if (1..=steps.len()).contains(&position) {
                        let category = steps[position - 1];
                        let rows = category_rows(category, &keymap_filter);
                        cursor = (cursor + 1).min(rows.saturating_sub(1));
                    } else if position == review_position {
                        let total = review_lines(settings, &steps, &selected).len();
                        cursor = (cursor + 1).min(total.saturating_sub(1));
                    }
                }
                KeyCode::Backspace
                    if position > 0
                        && position <= steps.len()
                        && steps[position - 1].key == KEYMAP_SELECTION_KEY
                        && !keymap_filter.is_empty() =>
                {
                    keymap_filter.pop();
                    cursor = 0;
                }
                KeyCode::Left | KeyCode::Backspace | KeyCode::Char('b') => {
                    position = position.saturating_sub(1);
                    cursor = 0;
                }
                KeyCode::Char(' ') if position == 0 => {
                    position = 1;
                    cursor = 0;
                }
                KeyCode::Char(' ') if (1..=steps.len()).contains(&position) => {
                    let category = steps[position - 1];
                    toggle_choice_filtered(category, &mut selected, cursor, &keymap_filter);
                }
                KeyCode::Char('a') | KeyCode::Char('A')
                    if (1..=steps.len()).contains(&position) =>
                {
                    let category = steps[position - 1];
                    if category.selection == SelectionMode::Multiple {
                        let choices = selected.entry(category.key.clone()).or_default();
                        if choices.len() == category.packages.len() {
                            choices.clear();
                        } else {
                            choices.extend(0..category.packages.len());
                        }
                    }
                }
                KeyCode::Enter => {
                    if position == review_position {
                        return Ok(Some(selection_result(&steps, &selected)));
                    }
                    if position == 0 {
                        position = 1;
                    } else {
                        let category = steps[position - 1];
                        if category.selection == SelectionMode::Single {
                            toggle_choice_filtered(
                                category,
                                &mut selected,
                                cursor,
                                &keymap_filter,
                            );
                        }
                        position += 1;
                    }
                    cursor = 0;
                }
                _ => {}
            }
            position = position.min(review_position);
        }
    }
}

fn keymap_category() -> io::Result<Category> {
    let output = Command::new("localectl").arg("list-keymaps").output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "localectl list-keymaps failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let mut keymaps: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|keymap| !keymap.is_empty())
        .map(str::to_owned)
        .collect();
    keymaps.sort_unstable();
    keymaps.dedup();
    if keymaps.is_empty() {
        return Err(io::Error::other(
            "localectl did not return any available keymaps",
        ));
    }

    Ok(Category {
        key: KEYMAP_SELECTION_KEY.to_owned(),
        title: "Keyboard keymap".to_owned(),
        selection: SelectionMode::Single,
        packages: keymaps
            .into_iter()
            .map(|name| Package {
                name,
                label: None,
                source: PackageSource::Pacman,
                systemd: None,
            })
            .collect(),
    })
}

fn category_rows(category: &Category, filter: &str) -> usize {
    filtered_package_indices(category, filter).len()
        + usize::from(category.selection == SelectionMode::Single)
}

fn filtered_package_indices(category: &Category, filter: &str) -> Vec<usize> {
    category
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| {
            category.key != KEYMAP_SELECTION_KEY
                || package
                    .name
                    .to_lowercase()
                    .contains(&filter.to_lowercase())
        })
        .map(|(index, _)| index)
        .collect()
}

fn toggle_choice_filtered(
    category: &Category,
    selected: &mut HashMap<String, HashSet<usize>>,
    row: usize,
    filter: &str,
) {
    let single = category.selection == SelectionMode::Single;
    let visible_packages = filtered_package_indices(category, filter);
    let choices = selected.entry(category.key.clone()).or_default();

    if single {
        choices.clear();
        if row > 0 {
            if let Some(package_index) = visible_packages.get(row - 1) {
                choices.insert(*package_index);
            }
        }
    } else if let Some(package_index) = visible_packages.get(row) {
        if !choices.insert(*package_index) {
            choices.remove(package_index);
        }
    }
}

fn selection_result(
    steps: &[&Category],
    selected: &HashMap<String, HashSet<usize>>,
) -> HashMap<String, Vec<String>> {
    steps
        .iter()
        .map(|category| {
            let mut indices: Vec<usize> = selected
                .get(&category.key)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            indices.sort_unstable();
            let packages = indices
                .into_iter()
                .filter_map(|index| category.packages.get(index))
                .map(|package| package.name.clone())
                .collect();
            (category.key.clone(), packages)
        })
        .collect()
}

// LAYOUT: arrange the header, steps, content, and command bar here.
fn render_wizard(
    stdout: &mut io::Stdout,
    settings: &Settings,
    info: &SystemInfo,
    dry_run: bool,
    steps: &[&Category],
    selected: &HashMap<String, HashSet<usize>>,
    position: usize,
    cursor: usize,
    keymap_filter: &str,
) -> io::Result<()> {
    let (width, height) = terminal::size()?;
    queue!(stdout, SetBackgroundColor(BLACK), Clear(ClearType::All))?;

    if width < MIN_WIDTH || height < MIN_HEIGHT {
        let message = format!("Terminal too small - at least {MIN_WIDTH}x{MIN_HEIGHT} required");
        write_at(
            stdout,
            centered_x(width, &message),
            height / 2,
            &message,
            PURPLE_LIGHT,
            BLACK,
            true,
            width,
        )?;
        queue!(stdout, ResetColor)?;
        return stdout.flush();
    }

    for (row, line) in LOGO.iter().enumerate() {
        write_at(
            stdout,
            centered_x(width, line),
            row as u16,
            line,
            PURPLE_LIGHT,
            BLACK,
            true,
            width,
        )?;
    }
    write_at(
        stdout,
        2,
        5,
        "ETHEREAN  /  ARCH LINUX SETUP",
        MUTED,
        BLACK,
        true,
        width.saturating_sub(4),
    )?;
    let counter = format!("STEP {:02}/{}", position + 1, steps.len() + 2);
    write_at(
        stdout,
        width.saturating_sub(counter.len() as u16 + 2),
        5,
        &counter,
        PURPLE_LIGHT,
        BLACK,
        true,
        counter.len() as u16,
    )?;
    write_at(
        stdout,
        0,
        6,
        &"-".repeat(width as usize),
        PURPLE,
        BLACK,
        false,
        width,
    )?;

    let side_x = 2;
    let side_width = (width / 3).clamp(22, 28);
    let content_x = side_x + side_width + 2;
    let content_width = width.saturating_sub(content_x + 2);
    let panel_y = 8;
    let panel_height = height.saturating_sub(10);
    let content_title = if position == 0 {
        "WELCOME"
    } else if position <= steps.len() {
        "SELECTION"
    } else {
        "REVIEW"
    };

    draw_panel(stdout, side_x, panel_y, side_width, panel_height, "STEPS")?;
    draw_panel(
        stdout,
        content_x,
        panel_y,
        content_width,
        panel_height,
        content_title,
    )?;
    render_sidebar(
        stdout,
        side_x,
        panel_y,
        side_width,
        panel_height,
        steps,
        selected,
        position,
    )?;

    if position == 0 {
        render_welcome(
            stdout,
            settings,
            info,
            dry_run,
            content_x,
            panel_y,
            content_width,
            panel_height,
        )?;
    } else if position <= steps.len() {
        render_category(
            stdout,
            steps[position - 1],
            selected,
            cursor,
            keymap_filter,
            content_x,
            panel_y,
            content_width,
            panel_height,
        )?;
    } else {
        render_review(
            stdout,
            settings,
            steps,
            selected,
            dry_run,
            cursor,
            content_x,
            panel_y,
            content_width,
            panel_height,
        )?;
    }

    let keymap_step = position > 0
        && position <= steps.len()
        && steps[position - 1].key == KEYMAP_SELECTION_KEY;
    render_footer(stdout, width, height, position, steps.len(), keymap_step)?;
    queue!(stdout, ResetColor)?;
    stdout.flush()
}

fn render_sidebar(
    stdout: &mut io::Stdout,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    steps: &[&Category],
    selected: &HashMap<String, HashSet<usize>>,
    position: usize,
) -> io::Result<()> {
    let row_count = steps.len() + 2;
    let visible = height.saturating_sub(4) as usize;
    let first = position
        .saturating_sub(visible.saturating_sub(1))
        .min(row_count.saturating_sub(visible));

    for offset in 0..visible.min(row_count) {
        let index = first + offset;
        let (label, count) = if index == 0 {
            ("Welcome".to_owned(), String::new())
        } else if index == row_count - 1 {
            ("Review".to_owned(), String::new())
        } else {
            let category = steps[index - 1];
            let count = selected
                .get(&category.key)
                .map_or(0, |choices| choices.len());
            (
                category.title.clone(),
                format!("{count}/{}", category.packages.len()),
            )
        };
        let active = index == position;
        let marker = if active { ">" } else { " " };
        let content_width = width.saturating_sub(4);
        let suffix_width = count.len() as u16 + 1;
        let title_width = content_width.saturating_sub(suffix_width);
        let title = clip(&label, title_width.saturating_sub(2) as usize);
        let mut line = format!("{marker} {title}");
        let padding = (title_width as usize).saturating_sub(line.chars().count());
        line.push_str(&" ".repeat(padding));
        line.push_str(&count);
        write_at(
            stdout,
            x + 2,
            y + 2 + offset as u16,
            &line,
            if active { TEXT } else { MUTED },
            if active { PURPLE } else { PANEL },
            active,
            content_width,
        )?;
    }
    Ok(())
}

fn render_welcome(
    stdout: &mut io::Stdout,
    settings: &Settings,
    info: &SystemInfo,
    dry_run: bool,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
) -> io::Result<()> {
    let lines = vec![
        "Select software and review your choices".to_owned(),
        "before starting any installation.".to_owned(),
        String::new(),
        format!("System: {} ({})", info.name, info.id),
        format!("Privileges: {}", info.privileges),
        format!(
            "Base packages: {} Pacman, {} AUR",
            settings.pacman_packages.len(),
            settings.aur_packages.len()
        ),
        format!(
            "Services: {}  |  Dotfile links: {}",
            settings.services.len(),
            settings.dotfiles.len()
        ),
    ];
    let mut row = y + 3;
    for line in lines.iter().take(height.saturating_sub(5) as usize) {
        write_at(
            stdout,
            x + 2,
            row,
            line,
            if line.is_empty() { MUTED } else { TEXT },
            PANEL,
            false,
            width.saturating_sub(4),
        )?;
        row += 1;
    }
    let panel_content_end = y + height.saturating_sub(1);
    if !info.is_arch && row < panel_content_end {
        write_at(
            stdout,
            x + 2,
            row,
            "WARNING: this is not an Arch Linux system",
            PURPLE_LIGHT,
            PANEL,
            true,
            width.saturating_sub(4),
        )?;
        row += 1;
    }
    if dry_run && row < panel_content_end {
        write_at(
            stdout,
            x + 2,
            row,
            "DRY RUN: no changes will be made",
            PURPLE_LIGHT,
            PANEL,
            true,
            width.saturating_sub(4),
        )?;
    }
    Ok(())
}

fn render_category(
    stdout: &mut io::Stdout,
    category: &Category,
    selected: &HashMap<String, HashSet<usize>>,
    cursor: usize,
    filter: &str,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
) -> io::Result<()> {
    let choices = selected.get(&category.key);
    let single = category.selection == SelectionMode::Single;
    let is_keymap = category.key == KEYMAP_SELECTION_KEY;
    let selected_count = choices.map_or(0, |set| set.len());
    let hint = if is_keymap {
        "Type to filter and choose"
    } else if single {
        "Choose one option"
    } else {
        "Select multiple options"
    };
    let heading = format!("{} - {hint}", category.title);
    write_at(
        stdout,
        x + 2,
        y + 2,
        &heading,
        MUTED,
        PANEL,
        false,
        width.saturating_sub(4),
    )?;

    if is_keymap {
        write_at(
            stdout,
            x + 2,
            y + 3,
            &format!("Filter: {filter}"),
            PURPLE_LIGHT,
            PANEL,
            false,
            width.saturating_sub(4),
        )?;
    }

    let visible_packages = filtered_package_indices(category, filter);
    let rows = visible_packages.len() + if single { 1 } else { 0 };
    let page_size = height.saturating_sub(if is_keymap { 7 } else { 6 }) as usize;
    let first = cursor.saturating_sub(page_size.saturating_sub(1));
    for row in first..rows.min(first + page_size) {
        let package_index = if single {
            row.checked_sub(1)
                .and_then(|index| visible_packages.get(index))
        } else {
            visible_packages.get(row)
        };
        let (label, marked, source) = match package_index {
            Some(package_index) => {
                let package = &category.packages[*package_index];
                (
                    package.label.as_deref().unwrap_or(&package.name),
                    choices.map_or(false, |set| set.contains(package_index)),
                    if is_keymap {
                        None
                    } else {
                        Some(package.source)
                    },
                )
            }
            None => (
                if is_keymap {
                    "Keep current keymap"
                } else {
                    "No package"
                },
                choices.map_or(true, |set| set.is_empty()),
                None,
            ),
        };
        let marker = if single {
            if marked { "(*)" } else { "( )" }
        } else if marked {
            "[x]"
        } else {
            "[ ]"
        };
        let source_label = match source {
            Some(PackageSource::Aur) => "  [AUR]",
            Some(PackageSource::Pacman) => "  [PACMAN]",
            Some(PackageSource::Flatpak) => "  [FLATPAK]",
            None => "",
        };
        let line = format!("{marker}  {label}{source_label}");
        let focused = row == cursor;
        let list_y = y + if is_keymap { 5 } else { 4 };
        write_at(
            stdout,
            x + 2,
            list_y + (row - first) as u16,
            &line,
            if focused { TEXT } else { MUTED },
            if focused { PURPLE } else { PANEL },
            focused || marked,
            width.saturating_sub(4),
        )?;
    }
    let count = format!(
        "{selected_count}/{} selected",
        category.packages.len()
    );
    write_at(
        stdout,
        x + 2,
        y + height.saturating_sub(2),
        &count,
        PURPLE_LIGHT,
        PANEL,
        true,
        width.saturating_sub(4),
    )
}

fn render_review(
    stdout: &mut io::Stdout,
    settings: &Settings,
    steps: &[&Category],
    selected: &HashMap<String, HashSet<usize>>,
    dry_run: bool,
    cursor: usize,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
) -> io::Result<()> {
    let lines = review_lines(settings, steps, selected);
    let page_size = height.saturating_sub(4) as usize;
    let first = cursor.saturating_sub(page_size.saturating_sub(1));
    for (offset, line) in lines.iter().skip(first).take(page_size).enumerate() {
        write_at(
            stdout,
            x + 2,
            y + 2 + offset as u16,
            line,
            if line.starts_with("Total") {
                PURPLE_LIGHT
            } else {
                TEXT
            },
            PANEL,
            line.starts_with("Total"),
            width.saturating_sub(4),
        )?;
    }
    if dry_run {
        write_at(
            stdout,
            x + 2,
            y + height.saturating_sub(2),
            "DRY RUN: the plan will only be displayed",
            PURPLE_LIGHT,
            PANEL,
            true,
            width.saturating_sub(4),
        )?;
    }
    Ok(())
}

fn review_lines(
    settings: &Settings,
    steps: &[&Category],
    selected: &HashMap<String, HashSet<usize>>,
) -> Vec<String> {
    let selection = selection_result(steps, selected);
    let plan = build_plan(settings, &selection);
    let package_count: usize = plan
        .iter()
        .map(|step| match &step.action {
            Action::Pacman(packages) | Action::Aur(packages) | Action::Flatpak(packages) => {
                packages.len()
            }
            _ => 0,
        })
        .sum();
    let aur_count: usize = plan
        .iter()
        .map(|step| match &step.action {
            Action::Aur(packages) => packages.len(),
            _ => 0,
        })
        .sum();

    let mut lines = vec![
        format!("Total: {package_count} packages, {aur_count} from AUR"),
        "Selections:".to_owned(),
    ];
    for category in steps {
        let mut indices: Vec<usize> = selected
            .get(&category.key)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        indices.sort_unstable();
        let labels: Vec<&str> = indices
            .into_iter()
            .filter_map(|index| category.packages.get(index))
            .map(|package| {
                package
                    .label
                    .as_deref()
                    .unwrap_or(package.name.as_str())
            })
            .collect();
        if labels.is_empty() {
            lines.push(format!("  {}: none", category.title));
        } else {
            lines.push(format!("  {}: {}", category.title, labels.join(", ")));
        }
    }
    lines.push(format!(
        "Base packages: {} Pacman, {} AUR",
        settings.pacman_packages.len(),
        settings.aur_packages.len()
    ));
    let services: Vec<&str> = plan
        .iter()
        .filter_map(|step| match &step.action {
            Action::Service(service) => Some(service.as_str()),
            _ => None,
        })
        .collect();
    lines.push(format!(
        "Systemd: {}  |  Dotfile: {}",
        if services.is_empty() {
            "none".to_owned()
        } else {
            services.join(", ")
        },
        settings.dotfiles.len()
    ));
    lines
}

// PANELS: draw the panels here; change borders and backgrounds here.
fn draw_panel(
    stdout: &mut io::Stdout,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    title: &str,
) -> io::Result<()> {
    if width < 3 || height < 3 {
        return Ok(());
    }
    let horizontal = format!("+{}+", "-".repeat(width.saturating_sub(2) as usize));
    write_at(stdout, x, y, &horizontal, PURPLE, BLACK, true, width)?;
    for row in 1..height - 1 {
        write_at(stdout, x, y + row, "|", PURPLE, PANEL, true, 1)?;
        write_at(
            stdout,
            x + width - 1,
            y + row,
            "|",
            PURPLE,
            PANEL,
            true,
            1,
        )?;
        write_at(
            stdout,
            x + 1,
            y + row,
            &" ".repeat(width.saturating_sub(2) as usize),
            TEXT,
            PANEL,
            false,
            width.saturating_sub(2),
        )?;
    }
    write_at(
        stdout,
        x,
        y + height - 1,
        &horizontal,
        PURPLE,
        BLACK,
        true,
        width,
    )?;
    write_at(
        stdout,
        x + 2,
        y + 1,
        title,
        PURPLE_LIGHT,
        PANEL,
        true,
        width.saturating_sub(4),
    )
}

fn render_footer(
    stdout: &mut io::Stdout,
    width: u16,
    height: u16,
    position: usize,
    step_count: usize,
    keymap_step: bool,
) -> io::Result<()> {
    let text = if position == 0 {
        "ENTER start   Q quit"
    } else if position == step_count + 1 {
        "UP/DOWN scroll   ENTER install   B back   Q quit"
    } else if keymap_step {
        "TYPE to filter  UP/DOWN choose  ENTER confirm  BACKSPACE clear/back"
    } else {
        "UP/DOWN move  SPACE select  A all/none  ENTER next  B back  Q quit"
    };
    write_at(
        stdout,
        2,
        height.saturating_sub(2),
        text,
        TEXT,
        PURPLE,
        true,
        width.saturating_sub(4),
    )
}

fn centered_x(width: u16, text: &str) -> u16 {
    width.saturating_sub(text.chars().count() as u16) / 2
}

fn clip(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

fn write_at(
    stdout: &mut io::Stdout,
    x: u16,
    y: u16,
    text: &str,
    foreground: Color,
    background: Color,
    bold: bool,
    max_width: u16,
) -> io::Result<()> {
    if max_width == 0 {
        return Ok(());
    }
    queue!(
        stdout,
        MoveTo(x, y),
        SetForegroundColor(foreground),
        SetBackgroundColor(background),
        SetAttribute(if bold { Attribute::Bold } else { Attribute::Reset }),
        Print(clip(text, max_width as usize)),
        SetAttribute(Attribute::Reset),
        ResetColor
    )
}
