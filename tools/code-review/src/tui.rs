// AI generated file, delete comment if you can vouch for the code
use crate::review::{DiffStyle, File, NoAssociatedPr, Review, Stack, Status};
use ansi_to_tui::IntoText;
use anyhow::{Context, Result, bail};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, enable_raw_mode},
};
use html2text::config::ImageRenderMode;
use pulldown_cmark::{Event as MarkdownEvent, Options, Parser, html};
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout, Margin, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::{OsStr, OsString},
    io,
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    rc::Rc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Duration,
};

const BG: Color = Color::from_u32(0x22_24_36);
const SIDEBAR_BG: Color = Color::from_u32(0x1e_20_30);
const SELECTED: Color = Color::from_u32(0x2f_33_4d);
const FG: Color = Color::from_u32(0xc8_d3_f5);
const MUTED: Color = Color::from_u32(0x82_8b_b8);
const BORDER: Color = Color::from_u32(0x3b_42_61);
const BLUE: Color = Color::from_u32(0x82_aa_ff);
const CYAN: Color = Color::from_u32(0x86_e1_fc);
const GREEN: Color = Color::from_u32(0xb8_db_87);
const CHANGED: Color = Color::from_u32(0x7c_a1_f2);
const RED: Color = Color::from_u32(0xe2_6a_75);
const YELLOW: Color = Color::from_u32(0xff_c7_77);
const MAGENTA: Color = Color::from_u32(0xc0_99_ff);
const TAB_DIVIDER: &str = " | ";

fn tab_titles(width: u16) -> [&'static str; 3] {
    [
        if width < 35 { "Files" } else { "Files changed" },
        "Description",
        "Stack",
    ]
}

const HELP: &[(&str, &[&str])] = &[
    (
        "Panes and tabs",
        &[
            "Ctrl-h / Ctrl-Left / Backspace: focus sidebar",
            "Ctrl-l / Ctrl-Right: focus diff",
            "Tab / Shift-Tab: switch sidebar tab",
        ],
    ),
    (
        "Files",
        &[
            "h / Left: collapse folder or go to parent",
            "l / Right: expand folder or enter its first row",
            "Enter: toggle folder or focus selected file's diff",
            "Space: toggle viewed on the highlighted file",
            "e: open the selected worktree file in $EDITOR",
            "s: toggle syntax colors with red/green diff backgrounds",
        ],
    ),
    (
        "Movement",
        &[
            "j / Down, k / Up: move down or up",
            "Ctrl-d / Ctrl-u: half page down or up",
            "Page Down / Page Up: full page down or up",
            "gg / Home, G / End: jump to top or bottom",
            "h / Left, l / Right: scroll the diff horizontally",
        ],
    ),
    (
        "Stack",
        &[
            "j / Down, k / Up: select a PR or Local review",
            "Left click: select a PR or Local review",
        ],
    ),
    (
        "Diff search",
        &[
            "/: type a literal query, Enter searches, Esc cancels",
            "Backspace: edit the query",
            "n / N: next or previous match across changed files",
        ],
    ),
    (
        "Mouse",
        &[
            "Left click: select files, toggle folders, switch tabs or focus a pane",
            "Wheel: scroll the pane under the pointer",
        ],
    ),
    (
        "General",
        &[
            "p: open the current review's PR on GitHub",
            "r: refresh the current review",
            "?: show help; ? or Esc closes it",
            "In help: j/k, arrows or Page Down/Up scroll",
            "q / Esc / Ctrl-c: quit",
        ],
    ),
];

fn display_text(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { '\u{fffd}' } else { ch })
        .collect()
}

fn description_text(markdown: &str, width: usize) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events = Parser::new_ext(markdown, options).map(|event| match event {
        MarkdownEvent::TaskListMarker(true) => MarkdownEvent::Text("[x] ".into()),
        MarkdownEvent::TaskListMarker(false) => MarkdownEvent::Text("[ ] ".into()),
        _ => event,
    });
    let mut rendered_html = String::new();
    html::push_html(&mut rendered_html, events);
    let text = html2text::config::plain_no_decorate()
        .use_doc_css()
        .allow_width_overflow()
        .empty_img_mode(ImageRenderMode::Filename)
        .add_css("[hidden], [aria-hidden=true], .d-none { display: none !important; }")
        .and_then(|renderer| renderer.string_from_read(rendered_html.as_bytes(), width));
    match text {
        Ok(text) if text.trim().is_empty() => "No description.".into(),
        Ok(text) => text.trim_end().to_owned(),
        Err(_) => "Could not render the description.".into(),
    }
}

fn name(path: &OsStr) -> String {
    display_text(&path.to_string_lossy())
}

fn themed(color: Color) -> Color {
    match color {
        Color::Black | Color::DarkGray => MUTED,
        Color::Red | Color::LightRed => RED,
        Color::Green | Color::LightGreen => GREEN,
        Color::Yellow | Color::LightYellow => YELLOW,
        Color::Blue | Color::LightBlue => BLUE,
        Color::Magenta | Color::LightMagenta => MAGENTA,
        Color::Cyan | Color::LightCyan => CYAN,
        Color::White | Color::Gray | Color::Reset => FG,
        other => other,
    }
}

fn styled_diff(bytes: &[u8]) -> Text<'static> {
    let output = String::from_utf8_lossy(bytes);
    let mut text = output.as_bytes().into_text().unwrap_or_else(|_| {
        Text::from(
            output
                .lines()
                .map(display_text)
                .map(Line::from)
                .collect::<Vec<_>>(),
        )
    });
    for line in &mut text.lines {
        for span in &mut line.spans {
            if span.content.chars().any(char::is_control) {
                span.content = display_text(&span.content).into();
            }
            span.style.fg = span.style.fg.map(themed);
        }
    }
    text
}

fn highlight(line: &Line<'static>, matched: &Range<usize>) -> Line<'static> {
    let mut spans = Vec::new();
    let mut start = 0;
    for span in &line.spans {
        let end = start + span.content.len();
        if matched.start < end && matched.end > start {
            let left = matched.start.max(start) - start;
            let right = matched.end.min(end) - start;
            for (text, style) in [
                (&span.content[..left], span.style),
                (&span.content[left..right], span.style.fg(BG).bg(YELLOW)),
                (&span.content[right..], span.style),
            ] {
                if !text.is_empty() {
                    spans.push(Span::styled(text.to_owned(), style));
                }
            }
        } else {
            spans.push(span.clone());
        }
        start = end;
    }
    let mut highlighted = line.clone();
    highlighted.spans = spans;
    highlighted
}

#[derive(Default)]
struct Directory {
    directories: BTreeMap<OsString, Directory>,
    files: BTreeMap<OsString, usize>,
}

impl Directory {
    fn from_files(files: &[File]) -> Self {
        let mut root = Self::default();
        for (index, file) in files.iter().enumerate() {
            let Some(name) = file.path.file_name() else {
                continue;
            };
            let mut dir = &mut root;
            for component in file.path.parent().into_iter().flat_map(Path::components) {
                dir = dir
                    .directories
                    .entry(component.as_os_str().to_owned())
                    .or_default();
            }
            dir.files.insert(name.to_owned(), index);
        }
        root
    }

    fn visible(&self, collapsed: &BTreeSet<PathBuf>) -> Vec<Row<'_>> {
        let mut rows = Vec::new();
        self.collect(&mut rows, collapsed, Path::new(""), 0, None);
        rows
    }

    fn collect<'b>(
        &'b self,
        rows: &mut Vec<Row<'b>>,
        collapsed: &BTreeSet<PathBuf>,
        dir: &Path,
        depth: usize,
        parent: Option<usize>,
    ) {
        for (name, children) in &self.directories {
            let path = dir.join(name);
            let closed = collapsed.contains(&path);
            let index = rows.len();
            rows.push(Row {
                name,
                depth,
                parent,
                kind: RowKind::Folder {
                    path: path.clone(),
                    closed,
                },
            });
            if !closed {
                children.collect(rows, collapsed, &path, depth + 1, Some(index));
            }
        }
        for (name, &file) in &self.files {
            rows.push(Row {
                name,
                depth,
                parent,
                kind: RowKind::File(file),
            });
        }
    }
}

struct Row<'a> {
    name: &'a OsStr,
    depth: usize,
    parent: Option<usize>,
    kind: RowKind,
}

enum RowKind {
    Folder { path: PathBuf, closed: bool },
    File(usize),
}

fn icon(status: Status) -> (&'static str, Color) {
    match status {
        Status::Added => ("+", GREEN),
        Status::Modified => ("~", CHANGED),
        Status::Removed => ("-", RED),
        Status::Renamed => ("R", CHANGED),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Sidebar,
    Diff,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Files,
    Description,
    Stack,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Files, Self::Description, Self::Stack];

    fn cycle(self, backwards: bool) -> Self {
        Self::ALL[(self as usize + if backwards { 2 } else { 1 }) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy)]
struct Panes {
    sidebar: Rect,
    tabs: Rect,
    body: Rect,
    diff: Rect,
}

struct Diff {
    text: Text<'static>,
    searchable: bool,
}

struct Hit {
    file: usize,
    row: usize,
    bytes: Range<usize>,
}

#[derive(Default)]
struct Search {
    input: Option<String>,
    query: String,
    hit: Option<Hit>,
    message: Option<&'static str>,
}

#[derive(Default)]
enum StackDiscovery {
    #[default]
    NotRequested,
    Loading(Receiver<Result<Option<Stack>>>),
    Ready(Result<Option<Stack>>),
}

#[derive(Default)]
struct StackState {
    discovery: StackDiscovery,
    list: ListState,
    reviews: BTreeMap<usize, Rc<Review>>,
    viewed: BTreeMap<Option<String>, BTreeSet<PathBuf>>,
    error: Option<String>,
}

impl StackState {
    fn data(&self) -> Option<&Stack> {
        match &self.discovery {
            StackDiscovery::Ready(Ok(stack)) => stack.as_ref(),
            _ => None,
        }
    }

    fn update(&mut self) {
        if let StackDiscovery::Loading(receiver) = &self.discovery {
            self.discovery = match receiver.try_recv() {
                Ok(result) => StackDiscovery::Ready(result),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    StackDiscovery::Ready(Err(anyhow::anyhow!("GitHub stack lookup stopped")))
                }
            };
        }
    }
}

enum Refreshed {
    Local(Review),
    Stack(Option<Stack>, Option<Review>),
}

struct Refresh {
    receiver: Receiver<Result<Refreshed>>,
    apply: bool,
}

struct App {
    review: Rc<Review>,
    stack: StackState,
    base: Option<String>,
    refresh: Option<Refresh>,
    tree: Directory,
    collapsed: BTreeSet<PathBuf>,
    list: ListState,
    selected_file: Option<usize>,
    viewed: BTreeSet<usize>,
    focus: Focus,
    tab: Tab,
    diffs: BTreeMap<usize, Diff>,
    diff_style: DiffStyle,
    diff_width: u16,
    search: Search,
    diff_row: usize,
    diff_col: u16,
    diff_end: usize,
    diff_right_edge: u16,
    description: Option<(usize, Vec<Line<'static>>)>,
    description_row: usize,
    description_end: usize,
    page: usize,
    pending_g: bool,
    action_notice: Option<String>,
    browser_result: Option<Receiver<io::Result<ExitStatus>>>,
    editor_request: Option<Command>,
    editor_notice: Option<String>,
    panes: Option<Panes>,
    help_row: Option<u16>,
    help_end: u16,
}

impl App {
    fn new(review: Review) -> Self {
        let review = Rc::new(review);
        let mut app = Self::for_review(Rc::clone(&review), StackState::default());
        app.stack.list.select(Some(0));
        app.stack.reviews.insert(0, review);
        app
    }

    fn for_review(review: Rc<Review>, stack: StackState) -> Self {
        let tree = Directory::from_files(&review.files);
        let collapsed = BTreeSet::new();
        let rows = tree.visible(&collapsed);
        let first = rows
            .iter()
            .enumerate()
            .find_map(|(row, entry)| match entry.kind {
                RowKind::File(file) => Some((row, file)),
                RowKind::Folder { .. } => None,
            });
        Self {
            review,
            stack,
            base: None,
            refresh: None,
            tree,
            collapsed,
            list: ListState::default().with_selected(first.map(|(row, _)| row)),
            selected_file: first.map(|(_, file)| file),
            viewed: BTreeSet::new(),
            focus: Focus::Sidebar,
            tab: Tab::Files,
            diffs: BTreeMap::new(),
            diff_style: DiffStyle::default(),
            diff_width: 0,
            search: Search::default(),
            diff_row: 0,
            diff_col: 0,
            diff_end: 0,
            diff_right_edge: 0,
            description: None,
            description_row: 0,
            description_end: 0,
            page: 1,
            pending_g: false,
            action_notice: None,
            browser_result: None,
            editor_request: None,
            editor_notice: None,
            panes: None,
            help_row: None,
            help_end: 0,
        }
    }

    fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab == Tab::Stack && matches!(self.stack.discovery, StackDiscovery::NotRequested) {
            let lookup = self.review.stack_lookup();
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(lookup());
            });
            self.stack.discovery = StackDiscovery::Loading(receiver);
        }
    }

    fn select_stack(&mut self, row: usize) {
        let current = self.stack.list.selected().unwrap_or_default();
        if current == row {
            return;
        }
        let review = match self.stack.reviews.get(&row) {
            Some(review) => Rc::clone(review),
            None => {
                let Some(stack) = self.stack.data() else {
                    return;
                };
                let Some(member) = row
                    .checked_sub(1)
                    .and_then(|index| stack.members.get(index))
                else {
                    return;
                };
                match self.review.stack_review(stack, member.number) {
                    Ok(review) => {
                        let review = Rc::new(review);
                        self.stack.reviews.insert(row, Rc::clone(&review));
                        review
                    }
                    Err(error) => {
                        self.stack.error =
                            Some(format!("Cannot open PR #{}: {error:#}", member.number));
                        return;
                    }
                }
            }
        };
        let mut stack = std::mem::take(&mut self.stack);
        stack.error = None;
        stack.list.select(Some(row));
        stack
            .viewed
            .insert(self.review_key(current), self.viewed_paths());
        let key = (row != 0).then(|| review.pr.as_ref().unwrap().url.clone());
        let viewed = Self::viewed_indices(&review, stack.viewed.remove(&key).unwrap_or_default());
        let refresh = self.refresh.take().map(|mut refresh| {
            refresh.apply = false;
            refresh
        });
        *self = Self {
            tab: self.tab,
            focus: self.focus,
            viewed,
            diff_style: self.diff_style,
            base: self.base.take(),
            refresh,
            browser_result: self.browser_result.take(),
            ..Self::for_review(review, stack)
        };
    }

    fn review_key(&self, row: usize) -> Option<String> {
        (row != 0).then(|| self.review.pr.as_ref().unwrap().url.clone())
    }

    fn viewed_paths(&self) -> BTreeSet<PathBuf> {
        self.viewed
            .iter()
            .map(|&index| self.review.files[index].path.clone())
            .collect()
    }

    fn viewed_indices(review: &Review, paths: BTreeSet<PathBuf>) -> BTreeSet<usize> {
        review
            .files
            .iter()
            .enumerate()
            .filter_map(|(index, file)| paths.contains(&file.path).then_some(index))
            .collect()
    }

    fn refresh_review(&mut self) {
        if self.refresh.is_some() {
            self.action_notice = Some("A refresh is already running.".into());
            return;
        }
        if self.stack.list.selected().unwrap_or_default() == 0 {
            let reload = self.review.local_refresh(self.base.clone());
            self.start_refresh(move || reload().map(Refreshed::Local));
        } else {
            let reload = self.review.stack_refresh();
            self.start_refresh(move || {
                reload().map(|(stack, review)| Refreshed::Stack(stack, review))
            });
        }
    }

    fn start_refresh(&mut self, reload: impl FnOnce() -> Result<Refreshed> + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(reload());
        });
        self.refresh = Some(Refresh {
            receiver,
            apply: true,
        });
    }

    fn update_refresh(&mut self) {
        let Some(refresh) = &self.refresh else { return };
        let result = match refresh.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("Refresh worker stopped")),
        };
        let apply = refresh.apply;
        self.refresh = None;
        if !apply {
            return;
        }
        let replacement = match &result {
            Ok(Refreshed::Local(review) | Refreshed::Stack(_, Some(review))) => Some(review),
            _ => None,
        };
        if let Some(replacement) = replacement
            && let Some(error) = &replacement.diff_error
            && self.review.can_keep_diff_for(replacement)
        {
            self.action_notice = Some(format!("Showing previous review: {error}"));
            return;
        }
        let mut notice = "Review refreshed.";
        let selected = self
            .selected_file
            .map(|index| self.review.files[index].path.clone());
        let viewed = self.viewed_paths();
        match result {
            Ok(Refreshed::Local(review)) => {
                let review = Rc::new(review);
                self.stack.reviews.clear();
                self.stack.reviews.insert(0, Rc::clone(&review));
                self.stack.discovery = StackDiscovery::NotRequested;
                self.replace_review(review, selected.as_deref(), viewed);
                self.open_tab(self.tab);
            }
            Ok(Refreshed::Stack(stack, review)) => {
                let key = self.review_key(self.stack.list.selected().unwrap_or_default());
                let refreshed_row = key
                    .as_deref()
                    .and_then(|url| stack.as_ref()?.row_for_url(url));
                self.stack.reviews.retain(|&row, _| row == 0);
                self.stack.discovery = StackDiscovery::Ready(Ok(stack));
                if let Some((row, review)) = refreshed_row.zip(review) {
                    let review = Rc::new(review);
                    self.stack.list.select(Some(row));
                    self.stack.reviews.insert(row, Rc::clone(&review));
                    self.replace_review(review, selected.as_deref(), viewed);
                } else {
                    self.stack.viewed.insert(key, viewed);
                    self.stack.list.select(Some(0));
                    let local = Rc::clone(&self.stack.reviews[&0]);
                    let viewed = self.stack.viewed.remove(&None).unwrap_or_default();
                    self.collapsed.clear();
                    self.replace_review(local, None, viewed);
                    notice = "PR is no longer in the stack; showing Local review.";
                }
            }
            Err(error) => {
                self.action_notice = Some(format!("Cannot refresh review: {error:#}"));
                return;
            }
        }
        self.stack.error = None;
        self.action_notice = Some(notice.into());
    }

    fn replace_review(
        &mut self,
        review: Rc<Review>,
        selected: Option<&Path>,
        viewed: BTreeSet<PathBuf>,
    ) {
        self.viewed = Self::viewed_indices(&review, viewed);
        self.tree = Directory::from_files(&review.files);
        let selected =
            selected.and_then(|path| review.files.iter().position(|file| file.path == path));
        if let Some(file) = selected {
            for folder in review.files[file].path.ancestors().skip(1) {
                self.collapsed.remove(folder);
            }
        }
        let rows = self.tree.visible(&self.collapsed);
        let find_row = |selected: Option<usize>| {
            rows.iter()
                .enumerate()
                .find_map(|(row, entry)| match entry.kind {
                    RowKind::File(file) if selected.is_none_or(|index| file == index) => {
                        Some((row, file))
                    }
                    _ => None,
                })
        };
        let first = find_row(selected).or_else(|| find_row(None));
        self.list = ListState::default().with_selected(
            first
                .map(|(row, _)| row)
                .or_else(|| (!rows.is_empty()).then_some(0)),
        );
        self.selected_file = first.map(|(_, file)| file);
        self.review = review;
        self.diffs.clear();
        self.diff_row = 0;
        self.diff_col = 0;
        self.diff_end = 0;
        self.diff_right_edge = 0;
        self.description = None;
        self.description_row = 0;
        self.description_end = 0;
        self.search.hit = None;
        self.search.message = None;
    }

    fn select(&mut self, row: usize, file: Option<usize>) {
        self.list.select(Some(row));
        if let Some(file) = file
            && self.selected_file != Some(file)
        {
            self.selected_file = Some(file);
            self.diff_row = 0;
            self.diff_col = 0;
            self.search.hit = None;
        }
    }

    fn toggle_viewed(&mut self) {
        if self.focus != Focus::Sidebar || self.tab != Tab::Files {
            return;
        }
        let rows = self.tree.visible(&self.collapsed);
        if let Some(row) = self.list.selected().and_then(|index| rows.get(index))
            && let RowKind::File(file) = row.kind
            && !self.viewed.remove(&file)
        {
            self.viewed.insert(file);
        }
    }

    fn load_diff(&mut self, file: usize) -> &Diff {
        self.diffs.entry(file).or_insert_with(|| {
            match self
                .review
                .diff(&self.review.files[file], self.diff_width, self.diff_style)
            {
                Ok(bytes) if !bytes.is_empty() => Diff {
                    text: styled_diff(&bytes),
                    searchable: true,
                },
                Ok(_) => Diff {
                    text: Text::from("No diff output."),
                    searchable: false,
                },
                Err(error) => Diff {
                    text: Text::styled(
                        display_text(&format!("{error:#}")),
                        Style::default().fg(RED),
                    ),
                    searchable: false,
                },
            }
        })
    }

    fn toggle_diff_style(&mut self) {
        self.diff_style = match self.diff_style {
            DiffStyle::SyntaxBackground => {
                self.action_notice = Some("Diff style: red/green foregrounds.".into());
                DiffStyle::Foreground
            }
            DiffStyle::Foreground if self.review.supports_change_style() => {
                self.action_notice =
                    Some("Diff style: syntax colors with red/green backgrounds.".into());
                DiffStyle::SyntaxBackground
            }
            DiffStyle::Foreground => {
                self.action_notice =
                    Some("Needs difft with --change-style on PATH; view unchanged.".into());
                return;
            }
        };
        self.diffs.clear();
    }

    fn find_match(&mut self, backwards: bool) {
        self.search.message = None;
        if self.search.query.is_empty() {
            return;
        }
        let Some(start) = self.selected_file else {
            self.search.message = Some("No changed files");
            return;
        };
        let count = self.review.files.len();
        let current = self.search.hit.as_ref().filter(|hit| hit.file == start);
        let boundary = current.map_or((self.diff_row, 0), |hit| (hit.row, hit.bytes.start));
        let include_boundary = current.is_none() && !backwards;
        let query = self.search.query.clone();
        let width = usize::from(self.diff_width);
        for step in 0..=count {
            let index = if backwards {
                (start + count - step) % count
            } else {
                (start + step) % count
            };
            let diff = self.load_diff(index);
            if !diff.searchable {
                continue;
            }
            let mut found = None;
            for (row, line) in diff.text.lines.iter().enumerate() {
                let plain = line
                    .spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>();
                for (column, text) in plain.match_indices(&query) {
                    let position = (row, column);
                    let ahead = if backwards {
                        position < boundary
                    } else {
                        position > boundary || (include_boundary && position == boundary)
                    };
                    if (step == 0 && !ahead) || (step == count && ahead) {
                        continue;
                    }
                    let hit = Hit {
                        file: index,
                        row,
                        bytes: column..column + text.len(),
                    };
                    let visible = Span::raw(&plain[..hit.bytes.end]).width() <= width;
                    let scroll = if visible {
                        0
                    } else {
                        Span::raw(&plain[..column]).width()
                    };
                    found = Some((hit, scroll));
                    if !backwards {
                        break;
                    }
                }
                if !backwards && found.is_some() {
                    break;
                }
            }
            if let Some((hit, column)) = found {
                self.jump_to_match(hit, column);
                return;
            }
        }
        self.search.hit = None;
        self.search.message = Some("No matches");
    }

    fn jump_to_match(&mut self, hit: Hit, column: usize) {
        let file = &self.review.files[hit.file];
        for folder in file.path.ancestors().skip(1) {
            self.collapsed.remove(folder);
        }
        let rows = self.tree.visible(&self.collapsed);
        if let Some(row) = rows
            .iter()
            .position(|row| matches!(row.kind, RowKind::File(index) if index == hit.file))
        {
            self.select(row, Some(hit.file));
        }
        self.focus = Focus::Diff;
        self.tab = Tab::Files;
        self.diff_row = hit.row;
        self.diff_col = u16::try_from(column).unwrap_or(u16::MAX);
        self.search.hit = Some(hit);
    }

    fn search_key(&mut self, key: KeyCode, control: bool) {
        let Some(input) = &mut self.search.input else {
            return;
        };
        match (key, control) {
            (KeyCode::Esc, false) => self.search.input = None,
            (KeyCode::Backspace, false) => {
                input.pop();
            }
            (KeyCode::Char(ch), false) if !ch.is_control() => input.push(ch),
            (KeyCode::Enter, false) => {
                let query = self.search.input.take().unwrap_or_default();
                if !query.is_empty() {
                    self.search.query = query;
                    self.search.hit = None;
                    self.find_match(false);
                }
            }
            _ => {}
        }
    }

    fn vertical(&mut self, offset: isize) {
        if self.focus == Focus::Diff {
            self.diff_row = self
                .diff_row
                .saturating_add_signed(offset)
                .min(self.diff_end);
        } else if self.tab == Tab::Description {
            self.description_row = self
                .description_row
                .saturating_add_signed(offset)
                .min(self.description_end);
        } else if self.tab == Tab::Stack {
            let count = self.stack.data().map_or(0, |stack| stack.members.len());
            let current = self.stack.list.selected().unwrap_or_default();
            self.select_stack(current.saturating_add_signed(offset).min(count));
        } else {
            let rows = self.tree.visible(&self.collapsed);
            if rows.is_empty() {
                return;
            }
            let current = self.list.selected().unwrap_or_default();
            let index = current.saturating_add_signed(offset).min(rows.len() - 1);
            let file = match rows[index].kind {
                RowKind::File(file) => Some(file),
                _ => None,
            };
            self.select(index, file);
        }
    }

    fn horizontal(&mut self, key: KeyCode) {
        let left = matches!(key, KeyCode::Left | KeyCode::Char('h'));
        if self.focus == Focus::Diff {
            if key != KeyCode::Enter {
                self.diff_col = self
                    .diff_col
                    .saturating_add_signed(if left { -4 } else { 4 })
                    .min(self.diff_right_edge);
            }
            return;
        }
        if self.tab != Tab::Files {
            return;
        }
        let Some(index) = self.list.selected() else {
            return;
        };
        let rows = self.tree.visible(&self.collapsed);
        let Some(row) = rows.get(index) else {
            return;
        };
        match &row.kind {
            RowKind::Folder {
                path,
                closed: false,
            } if left || key == KeyCode::Enter => {
                self.collapsed.insert(path.clone());
            }
            RowKind::Folder { path, closed: true } if !left => {
                self.collapsed.remove(path);
            }
            RowKind::Folder { closed: false, .. } if !left => {
                self.vertical(1);
            }
            _ if left => {
                if let Some(parent) = row.parent {
                    self.select(parent, None);
                }
            }
            RowKind::File(_) if key == KeyCode::Enter => self.focus = Focus::Diff,
            _ => {}
        }
    }

    fn key(&mut self, event: KeyEvent) -> bool {
        self.key_with_browser(event, open_browser)
    }

    fn key_with_browser(
        &mut self,
        event: KeyEvent,
        open: impl FnOnce(&str) -> io::Result<Receiver<io::Result<ExitStatus>>>,
    ) -> bool {
        if event.kind == KeyEventKind::Release {
            return false;
        }
        self.action_notice = None;
        let key = event.code;
        let control = event.modifiers.contains(KeyModifiers::CONTROL);
        let plain_g = key == KeyCode::Char('g') && event.modifiers.is_empty();
        let pending_g = self.pending_g;
        if !plain_g {
            self.pending_g = false;
        }
        if key == KeyCode::Char('c') && control {
            return true;
        }
        if self.editor_notice.is_some() {
            if matches!(key, KeyCode::Esc | KeyCode::Enter) {
                self.editor_notice = None;
            }
            return false;
        }
        if self.search.input.is_some() {
            self.search_key(key, control);
            return false;
        }
        if let Some(row) = &mut self.help_row {
            match (key, control) {
                (KeyCode::Char('?') | KeyCode::Esc, false) => self.help_row = None,
                (KeyCode::Char('j') | KeyCode::Down, false) => {
                    *row = row.saturating_add(1).min(self.help_end)
                }
                (KeyCode::Char('k') | KeyCode::Up, false) => *row = row.saturating_sub(1),
                (KeyCode::PageDown, false) => {
                    *row = row.saturating_add(self.page as u16).min(self.help_end)
                }
                (KeyCode::PageUp, false) => *row = row.saturating_sub(self.page as u16),
                _ => {}
            }
            return false;
        }
        match (key, control) {
            (KeyCode::Char('q') | KeyCode::Esc, false) => return true,
            (KeyCode::Char('?'), false) => self.help_row = Some(0),
            (KeyCode::Char(' '), false) => self.toggle_viewed(),
            (KeyCode::Char('s'), false)
                if event.kind == KeyEventKind::Press && event.modifiers.is_empty() =>
            {
                self.toggle_diff_style();
            }
            (KeyCode::Char('r'), false)
                if event.kind == KeyEventKind::Press && event.modifiers.is_empty() =>
            {
                self.refresh_review();
            }
            (KeyCode::Char('/'), false) => self.search.input = Some(String::new()),
            (KeyCode::Char('n'), false) => self.find_match(false),
            (KeyCode::Char('N'), false) => self.find_match(true),
            (KeyCode::Char('h') | KeyCode::Left, true) | (KeyCode::Backspace, false) => {
                self.focus = Focus::Sidebar;
            }
            (KeyCode::Char('l') | KeyCode::Right, true) => self.focus = Focus::Diff,
            (KeyCode::Tab | KeyCode::BackTab, false) => {
                self.open_tab(self.tab.cycle(
                    key == KeyCode::BackTab || event.modifiers.contains(KeyModifiers::SHIFT),
                ));
                self.focus = Focus::Sidebar;
            }
            (KeyCode::Char('j') | KeyCode::Down, false) => self.vertical(1),
            (KeyCode::Char('k') | KeyCode::Up, false) => self.vertical(-1),
            (KeyCode::Char('d'), true) => self.vertical((self.page / 2).max(1) as isize),
            (KeyCode::Char('u'), true) => self.vertical(-((self.page / 2).max(1) as isize)),
            (KeyCode::PageDown, false) => self.vertical(self.page as isize),
            (KeyCode::PageUp, false) => self.vertical(-(self.page as isize)),
            (KeyCode::Home, false) => self.vertical(isize::MIN),
            (KeyCode::Char('g'), false) if plain_g && event.kind == KeyEventKind::Press => {
                self.pending_g = !pending_g;
                if pending_g {
                    self.vertical(isize::MIN);
                }
            }
            (KeyCode::Char('e'), false)
                if event.kind == KeyEventKind::Press && event.modifiers.is_empty() =>
            {
                match self.prepare_editor() {
                    Ok(command) => self.editor_request = Some(command),
                    Err(error) => self.editor_notice = Some(format!("{error:#}")),
                }
            }
            (KeyCode::Char('p'), false)
                if event.kind == KeyEventKind::Press && event.modifiers.is_empty() =>
            {
                self.action_notice = match &self.review.pr {
                    Ok(pr)
                        if pr.url.starts_with("https://")
                            && !pr.url.chars().any(|c| c.is_whitespace() || c.is_control()) =>
                    {
                        match open(&pr.url) {
                            Ok(result) => {
                                self.browser_result = Some(result);
                                None
                            }
                            Err(error) => Some(format!("Cannot open PR in browser: {error}")),
                        }
                    }
                    Ok(_) => Some("The current PR has an invalid GitHub URL.".to_owned()),
                    Err(error) if error.is::<NoAssociatedPr>() => {
                        Some("No GitHub PR for the current review.".to_owned())
                    }
                    Err(error) => Some(format!("PR lookup failed: {error:#}")),
                };
            }
            (KeyCode::Char('G') | KeyCode::End, false) => self.vertical(isize::MAX),
            (KeyCode::Char('h' | 'l') | KeyCode::Left | KeyCode::Right | KeyCode::Enter, false) => {
                self.horizontal(key)
            }
            _ => {}
        }
        false
    }

    fn prepare_editor(&self) -> Result<Command> {
        let file = self
            .selected_file
            .and_then(|index| self.review.files.get(index))
            .context("No file selected.")?;
        let path = self.review.editable_path(file)?;
        let editor = env::var("EDITOR").context("Set $EDITOR to your editor command.")?;
        editor_command(&editor, &path)
    }

    fn update_browser(&mut self) {
        let Some(result) = &self.browser_result else {
            return;
        };
        let error = match result.try_recv() {
            Ok(Ok(status)) if status.success() => None,
            Ok(Ok(status)) => Some(format!("browser opener returned {status}")),
            Ok(Err(error)) => Some(error.to_string()),
            Err(TryRecvError::Disconnected) => Some("browser opener status unavailable".into()),
            Err(TryRecvError::Empty) => return,
        };
        self.browser_result = None;
        if let Some(error) = error {
            self.action_notice = Some(format!("Cannot open PR in browser: {error}"));
        }
    }

    fn mouse(&mut self, event: MouseEvent) {
        if self.help_row.is_some() || self.search.input.is_some() || self.editor_notice.is_some() {
            return;
        }
        let Some(panes) = self.panes else { return };
        let position = Position::new(event.column, event.row);
        let focus = if panes.sidebar.contains(position) {
            Focus::Sidebar
        } else if panes.diff.contains(position) {
            Focus::Diff
        } else {
            return;
        };
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.focus = focus;
                self.action_notice = None;
                if panes.tabs.contains(position) {
                    let column = usize::from(event.column - panes.tabs.x);
                    let mut start = 0;
                    for (tab, title) in Tab::ALL.into_iter().zip(tab_titles(panes.tabs.width)) {
                        if (start..start + title.len()).contains(&column) {
                            self.open_tab(tab);
                            break;
                        }
                        start += title.len() + TAB_DIVIDER.len();
                    }
                } else if self.tab == Tab::Stack && panes.body.contains(position) {
                    self.select_stack(
                        self.stack.list.offset() + usize::from(event.row - panes.body.y),
                    );
                } else if self.tab == Tab::Files && panes.body.contains(position) {
                    let index = self.list.offset() + usize::from(event.row - panes.body.y);
                    let rows = self.tree.visible(&self.collapsed);
                    match rows.get(index).map(|row| &row.kind) {
                        Some(RowKind::File(file)) => self.select(index, Some(*file)),
                        Some(RowKind::Folder { .. }) => {
                            self.select(index, None);
                            self.horizontal(KeyCode::Enter);
                        }
                        None => {}
                    }
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.focus = focus;
                self.action_notice = None;
                self.vertical(if event.kind == MouseEventKind::ScrollUp {
                    -3
                } else {
                    3
                });
            }
            _ => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::default().style(Style::default().bg(BG)), area);
        if area.width < 51 || area.height < 8 {
            self.panes = None;
            frame.render_widget(
                Paragraph::new("Enlarge the terminal to review. q: quit")
                    .style(Style::default().fg(FG)),
                area,
            );
            return;
        }
        let [header, content, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let [sidebar, diff] = Layout::horizontal([
            Constraint::Length((area.width / 3).clamp(29, 42)),
            Constraint::Min(1),
        ])
        .areas(content);
        let [tabs, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)])
            .areas(sidebar.inner(Margin::new(1, 1)));
        let panes = Panes {
            sidebar,
            tabs,
            body,
            diff,
        };
        self.panes = Some(panes);
        self.page = usize::from(content.height.saturating_sub(if self.focus == Focus::Diff {
            2
        } else {
            3
        }))
        .max(1);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    " CODE REVIEW  ",
                    Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
                ),
                Span::styled(display_text(&self.review.scope), Style::default().fg(FG)),
            ])),
            header,
        );
        self.draw_sidebar(frame, panes);
        self.draw_diff(frame, diff);
        self.draw_footer(frame, footer);
        if let Some(notice) = &self.editor_notice {
            draw_editor_notice(frame, content, notice);
        } else if self.help_row.is_some() {
            self.draw_help(frame, content);
        }
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let status = if let Some(input) = &self.search.input {
            let width = usize::from(area.width.saturating_sub(2));
            let mut start = input.len();
            for (offset, _) in input.char_indices().rev() {
                if Span::raw(&input[offset..]).width() > width {
                    break;
                }
                start = offset;
            }
            format!("/{}", &input[start..])
        } else if let Some(notice) = &self.action_notice {
            display_text(notice)
        } else if self.refresh.as_ref().is_some_and(|refresh| refresh.apply) {
            "Refreshing review...".into()
        } else if self.tab == Tab::Stack
            && let Some(error) = &self.stack.error
        {
            display_text(error)
        } else if let Some(message) = self.search.message {
            format!(" {message}: /{}", self.search.query)
        } else {
            " ? help | / search | arrows/hjkl move | q quit".to_owned()
        };
        frame.render_widget(
            Paragraph::new(status).style(Style::default().fg(MUTED)),
            area,
        );
    }

    fn draw_help(&mut self, frame: &mut Frame, content: Rect) {
        let width = content.width.min(70);
        let area = Rect::new(
            content.x + (content.width - width) / 2,
            content.y,
            width,
            content.height,
        );
        let block = panel(" Keybindings (? / Esc to close) ", true, SIDEBAR_BG);
        let inner = block.inner(area);
        let lines = HELP
            .iter()
            .flat_map(|(section, bindings)| {
                std::iter::once(Line::styled(
                    *section,
                    Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
                ))
                .chain(bindings.iter().flat_map(|binding| {
                    textwrap::wrap(binding, usize::from(inner.width))
                        .into_iter()
                        .map(|text| Line::raw(text.into_owned()))
                }))
                .chain(std::iter::once(Line::default()))
            })
            .collect::<Vec<_>>();
        self.help_end = lines.len().saturating_sub(usize::from(inner.height)) as u16;
        let row = self.help_row.unwrap_or(0).min(self.help_end);
        self.help_row = Some(row);
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(lines)
                .style(Style::default().fg(FG))
                .block(block)
                .scroll((row, 0)),
            area,
        );
    }

    fn draw_sidebar(
        &mut self,
        frame: &mut Frame,
        Panes {
            sidebar,
            tabs,
            body,
            ..
        }: Panes,
    ) {
        let block = panel(" Review ", self.focus == Focus::Sidebar, SIDEBAR_BG);
        frame.render_widget(block, sidebar);
        frame.render_widget(
            Tabs::new(tab_titles(tabs.width))
                .select(self.tab as usize)
                .padding("", "")
                .divider(TAB_DIVIDER)
                .highlight_style(Style::default().fg(BLUE).add_modifier(Modifier::BOLD))
                .style(Style::default().fg(MUTED)),
            tabs,
        );
        if self.tab == Tab::Description {
            self.draw_description(frame, body);
            return;
        }
        if self.tab == Tab::Stack {
            self.draw_stack(frame, body);
            return;
        }
        let rows = self.tree.visible(&self.collapsed);
        if rows.is_empty() {
            frame.render_widget(
                Paragraph::new("No changed files.").style(Style::default().fg(MUTED)),
                body,
            );
            return;
        }
        let items = rows.iter().map(|row| {
            let mut viewed = false;
            let (glyph, color) = match row.kind {
                RowKind::Folder { closed, .. } => {
                    (if closed { "\u{25b8}" } else { "\u{25be}" }, BLUE)
                }
                RowKind::File(file) => {
                    viewed = self.viewed.contains(&file);
                    icon(self.review.files[file].status)
                }
            };
            let mut line = Line::from(vec![
                Span::raw("  ".repeat(row.depth)),
                Span::styled(glyph, Style::default().fg(color)),
                Span::raw(match row.kind {
                    RowKind::File(_) if viewed => " [x]",
                    RowKind::File(_) => " [ ]",
                    _ => "",
                }),
                Span::raw(format!(" {}", name(row.name))),
            ]);
            if viewed {
                for span in &mut line.spans {
                    span.style = span.style.fg(MUTED);
                }
            }
            ListItem::new(line)
        });
        frame.render_stateful_widget(
            List::new(items)
                .style(Style::default().fg(FG))
                .highlight_style(Style::default().bg(SELECTED).add_modifier(Modifier::BOLD)),
            body,
            &mut self.list,
        );
    }

    fn draw_stack(&mut self, frame: &mut Frame, area: Rect) {
        let mut items = vec![ListItem::new("Local review")];
        let message = match &self.stack.discovery {
            StackDiscovery::Ready(Ok(Some(stack))) => {
                items.extend(stack.members.iter().map(|member| {
                    ListItem::new(format!(
                        "#{} {}",
                        member.number,
                        display_text(member.branch())
                    ))
                }));
                None
            }
            StackDiscovery::Ready(Ok(None)) => {
                Some("No native GitHub stack for this PR.".to_owned())
            }
            StackDiscovery::Ready(Err(error)) => {
                Some(format!("GitHub stack unavailable: {error:#}"))
            }
            StackDiscovery::Loading(_) => Some("Loading GitHub stack...".to_owned()),
            StackDiscovery::NotRequested => None,
        };
        if let Some(message) = message {
            items.extend(
                textwrap::wrap(&display_text(&message), usize::from(area.width).max(1))
                    .into_iter()
                    .map(|line| ListItem::new(line.into_owned()).style(Style::default().fg(MUTED))),
            );
        }
        frame.render_stateful_widget(
            List::new(items)
                .style(Style::default().fg(FG))
                .highlight_style(Style::default().bg(SELECTED).add_modifier(Modifier::BOLD)),
            area,
            &mut self.stack.list,
        );
    }

    fn draw_description(&mut self, frame: &mut Frame, area: Rect) {
        let width = usize::from(area.width).max(1);
        if !matches!(self.description, Some((cached, _)) if cached == width) {
            self.description = Some((width, self.description_lines(width)));
        }
        let Some((_, lines)) = &self.description else {
            return;
        };
        self.description_end = lines.len().saturating_sub(usize::from(area.height));
        self.description_row = self.description_row.min(self.description_end);
        let visible = lines
            .iter()
            .skip(self.description_row)
            .take(usize::from(area.height))
            .cloned()
            .collect::<Vec<_>>();
        frame.render_widget(Paragraph::new(visible), area);
    }

    fn description_lines(&self, width: usize) -> Vec<Line<'static>> {
        let wrap = |lines: &str, color| {
            lines
                .split('\n')
                .flat_map(|line| {
                    let clean = display_text(&line.trim_end_matches('\r').replace('\t', "    "));
                    textwrap::wrap(&clean, width)
                        .into_iter()
                        .map(|text| Line::styled(text.into_owned(), Style::default().fg(color)))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        match &self.review.pr {
            Ok(pr) => {
                let mut lines = wrap(&format!("#{} {}", pr.number, pr.title), BLUE);
                let author = pr
                    .author
                    .as_ref()
                    .map(|a| a.login.as_str())
                    .unwrap_or("Unknown author");
                let state = if pr.is_draft { "DRAFT" } else { &pr.state };
                lines.extend(wrap(
                    &format!(
                        "{state} | {author}\n{} <- {}\n{}\n",
                        pr.base_ref_name, pr.head_ref_name, pr.url
                    ),
                    MUTED,
                ));
                lines.extend(wrap(&description_text(&pr.body, width), FG));
                lines
            }
            Err(error) => wrap(&format!("PR details unavailable\n\n{error:#}"), MUTED),
        }
    }

    fn draw_diff(&mut self, frame: &mut Frame, area: Rect) {
        let Some(index) = self.selected_file else {
            let block = panel(" Diff ", self.focus == Focus::Diff, BG);
            if let Some(error) = &self.review.diff_error {
                frame.render_widget(
                    Paragraph::new(display_text(error))
                        .style(Style::default().fg(RED))
                        .wrap(Wrap { trim: true })
                        .block(block),
                    area,
                );
            } else {
                frame.render_widget(block, area);
            }
            return;
        };
        let file = &self.review.files[index];
        let (glyph, color) = icon(file.status);
        let destination = name(file.path.as_os_str());
        let path = match &file.origin {
            Some(origin) => format!("{} \u{2192} {destination}", name(origin.as_os_str())),
            None => destination,
        };
        let title = Line::from(vec![
            Span::raw(" "),
            Span::styled(glyph, Style::default().fg(color)),
            Span::raw(format!(" {path} ")),
        ]);
        let block = panel(title, self.focus == Focus::Diff, BG);
        let inner = block.inner(area);
        let width = inner.width;
        if self.diff_width != width {
            self.diff_width = width;
            self.diffs.clear();
            self.search.hit = None;
        }
        self.load_diff(index);
        frame.render_widget(block, area);
        if let Some(Diff { text, .. }) = self.diffs.get(&index) {
            let overflow = text.width().saturating_sub(usize::from(width));
            self.diff_right_edge = u16::try_from(overflow).unwrap_or(u16::MAX);
            self.diff_col = self.diff_col.min(self.diff_right_edge);
            self.diff_end = text.lines.len().saturating_sub(usize::from(inner.height));
            self.diff_row = self.diff_row.min(self.diff_end);
            let lines = text
                .lines
                .iter()
                .enumerate()
                .skip(self.diff_row)
                .take(usize::from(inner.height))
                .map(|(row, line)| match &self.search.hit {
                    Some(hit) if hit.file == index && hit.row == row => highlight(line, &hit.bytes),
                    _ => line.clone(),
                })
                .collect::<Vec<_>>();
            frame.render_widget(
                Paragraph::new(lines)
                    .style(Style::default().fg(FG))
                    .scroll((0, self.diff_col)),
                inner,
            );
        }
    }
}

fn panel<'a>(title: impl Into<Line<'a>>, focused: bool, background: Color) -> Block<'a> {
    Block::bordered()
        .borders(Borders::ALL)
        .title(title)
        .style(Style::default().fg(FG).bg(background))
        .border_style(Style::default().fg(if focused { BLUE } else { BORDER }))
}

fn draw_editor_notice(frame: &mut Frame, content: Rect, notice: &str) {
    let width = content.width.min(64);
    let notice = display_text(notice);
    let height =
        ((textwrap::wrap(&notice, usize::from(width - 2)).len() + 2) as u16).min(content.height);
    let area = Rect::new(
        content.x + (content.width - width) / 2,
        content.y + (content.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(notice)
            .style(Style::default().fg(YELLOW))
            .block(panel(" Editor (Esc / Enter to close) ", true, SIDEBAR_BG))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn editor_command(editor: &str, path: &Path) -> Result<Command> {
    let words = shell_words::split(editor).context("Invalid quoting in $EDITOR")?;
    let (program, args) = words
        .split_first()
        .context("Set $EDITOR to your editor command.")?;
    if program.is_empty() {
        bail!("Set $EDITOR to your editor command.");
    }
    let mut command = Command::new(program);
    command.args(args).arg(path);
    Ok(command)
}

fn run_editor(
    terminal: &mut DefaultTerminal,
    mut command: Command,
) -> io::Result<io::Result<ExitStatus>> {
    let _interrupt = EditorInterrupt::catch()?;
    execute!(terminal.backend_mut(), DisableMouseCapture)?;
    ratatui::try_restore()?;
    terminal.show_cursor()?;
    let status = command.status();
    enable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        EnterAlternateScreen,
        EnableMouseCapture
    )?;
    terminal.clear()?;
    Ok(status)
}

struct EditorInterrupt(libc::sigaction);

impl EditorInterrupt {
    fn catch() -> io::Result<Self> {
        // A caught handler resets on exec; SIG_IGN would also disable Ctrl-C in the editor.
        extern "C" fn handle_interrupt(_: libc::c_int) {}

        // SAFETY: Both sigaction structs are initialized, and the handler accesses no state.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            let mut previous: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handle_interrupt as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(libc::SIGINT, &action, &mut previous) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(previous))
        }
    }
}

impl Drop for EditorInterrupt {
    fn drop(&mut self) {
        // SAFETY: This restores the valid disposition returned by sigaction.
        unsafe {
            libc::sigaction(libc::SIGINT, &self.0, std::ptr::null_mut());
        }
    }
}

fn open_browser(url: &str) -> io::Result<Receiver<io::Result<ExitStatus>>> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    launch_browser(Command::new(opener), url)
}

fn launch_browser(mut opener: Command, url: &str) -> io::Result<Receiver<io::Result<ExitStatus>>> {
    let mut child = opener
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(child.wait());
    });
    Ok(receiver)
}

pub fn run(terminal: &mut DefaultTerminal, review: Review, base: Option<String>) -> Result<()> {
    let _mouse = MouseCapture;
    execute!(terminal.backend_mut(), EnableMouseCapture)?;
    let mut app = App::new(review);
    app.base = base;
    loop {
        app.stack.update();
        app.update_refresh();
        app.update_browser();
        terminal.draw(|frame| app.draw(frame))?;
        if (matches!(app.stack.discovery, StackDiscovery::Loading(_))
            || app.browser_result.is_some()
            || app.refresh.is_some())
            && !event::poll(Duration::from_millis(100))?
        {
            continue;
        }
        match event::read()? {
            Event::Key(key) if app.key(key) => return Ok(()),
            Event::Mouse(mouse) => app.mouse(mouse),
            _ => {}
        }
        if let Some(command) = app.editor_request.take() {
            app.editor_notice = match run_editor(terminal, command)? {
                Ok(status) if status.success() => None,
                Ok(status) => Some(format!("Editor exited with {status}.")),
                Err(error) => Some(format!("Cannot run $EDITOR: {error}")),
            };
            app.diffs.clear();
            app.search.hit = None;
        }
    }
}

struct MouseCapture;

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::tests::{failed_pr_lookup, fixture, load, stack_fixture, write};
    use ratatui::{Terminal, backend::TestBackend};
    use std::os::unix::process::ExitStatusExt;

    fn cache_diff(app: &mut App, file: usize, text: Text<'static>) {
        app.diff_width = 49;
        app.diffs.insert(
            file,
            Diff {
                text,
                searchable: true,
            },
        );
    }

    #[test]
    fn selecting_another_file_keeps_cached_diffs_for_this_review() {
        let temp = fixture();
        write(temp.path(), "a.rs", "first");
        write(temp.path(), "b.rs", "second");
        let mut app = App::new(load(temp.path(), None, None));
        cache_diff(&mut app, 0, Text::from("First cached diff"));
        cache_diff(&mut app, 1, Text::from("Second cached diff"));
        for (direction, file) in [(KeyCode::Down, 1), (KeyCode::Up, 0)] {
            app.key(KeyEvent::new(direction, KeyModifiers::NONE));
            assert_eq!(app.selected_file, Some(file));
            assert_eq!(app.diffs.len(), 2, "navigation evicted a cached diff");
        }
    }

    #[test]
    #[ignore = "requires external difft executable on PATH"]
    fn s_switches_diff_style_when_supported_by_external_difft() {
        let help = Command::new("difft").arg("--help").output().unwrap();
        assert!(help.status.success());
        let supported = String::from_utf8_lossy(&help.stdout).contains("--change-style <");
        let temp = fixture();
        write(
            temp.path(),
            "edit.rs",
            "const VALUE: &str = \"changed token\";\n",
        );
        write(
            temp.path(),
            "new.rs",
            "const VALUE: &str = \"search needle\";\n",
        );
        let mut app = App::new(load(temp.path(), None, None));
        let mut terminal = Terminal::new(TestBackend::new(95, 15)).unwrap();
        let press =
            |app: &mut App, ch| app.key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        let token_style = |diff: &Diff, token: &str| {
            diff.text
                .lines
                .iter()
                .flat_map(|line| &line.spans)
                .find(|span| span.content.contains(token))
                .unwrap_or_else(|| panic!("{token} missing in {:?}", diff.text))
                .style
        };
        terminal.draw(|frame| app.draw(frame)).unwrap();
        press(&mut app, ' ');
        app.search.query = "needle".into();
        let original = token_style(&app.diffs[&0], "changed token");
        assert_eq!(original.fg, Some(GREEN));
        assert!(matches!(original.bg, None | Some(Color::Reset)));

        assert!(!press(&mut app, 's'));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        if !supported {
            assert_eq!(app.diff_style, DiffStyle::Foreground);
            assert_eq!(token_style(&app.diffs[&0], "changed token"), original);
            assert!(terminal.backend().to_string().contains("--change-style"));
            assert_eq!(app.viewed, BTreeSet::from([0]));
            assert_eq!(app.search.query, "needle");
            return;
        }

        assert_eq!(app.diff_style, DiffStyle::SyntaxBackground);
        let syntax = token_style(&app.diffs[&0], "changed token");
        assert_eq!(syntax.fg, Some(MAGENTA));
        assert!(matches!(syntax.bg, Some(Color::Rgb(..))));
        assert_eq!(app.viewed, BTreeSet::from([0]));
        press(&mut app, 'n');
        assert_eq!(app.search.hit.as_ref().unwrap().file, 1);
        assert!(app.diffs.contains_key(&0));
        let untracked = token_style(&app.diffs[&1], "search needle");
        assert_eq!(untracked.fg, Some(MAGENTA));
        assert_eq!(untracked.bg, syntax.bg);
        press(&mut app, 's');
        assert!(app.diffs.is_empty());
        assert_eq!(app.diff_style, DiffStyle::Foreground);
        assert_eq!(app.search.hit.as_ref().unwrap().file, 1);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert_eq!(token_style(&app.diffs[&1], "search needle").fg, Some(GREEN));
        assert!(matches!(
            token_style(&app.diffs[&1], "search needle").bg,
            None | Some(Color::Reset)
        ));
    }

    #[test]
    fn renders_markdown_without_source_delimiters() {
        let text = description_text("## Summary\n\n- **Fix** the *display* using `gh`.\n", 60);
        assert!(text.contains("Summary"));
        assert!(text.contains("Fix the display using gh."), "{text}");
        assert!(!text.contains('`'));

        let text = description_text(
            "[Read docs](https://example.invalid)\n\n- [x] Follow-up\n\n```html\n<div>literal code</div>\n```",
            60,
        );
        assert!(text.contains("Read docs"));
        assert!(!text.contains("https://example.invalid"));
        assert!(text.contains("[x] Follow-up"), "{text}");
        assert!(text.contains("<div>literal code</div>"));
        assert!(!text.contains("```"));
    }

    #[test]
    fn hides_invisible_html_and_retains_visible_text() {
        let text = description_text(
            r#"<p>Visible <strong>HTML</strong> &amp; text</p>
<!-- [![Hidden badge](https://example.invalid/badge)](https://example.invalid) -->
<div hidden><a href="https://example.invalid"><img alt="Hidden image" src="https://example.invalid/badge"></a></div>
<div aria-hidden="true">Hidden accessibility tree</div>
<div class="d-none">Hidden GitHub class</div>
<div style="DISPLAY: none">Hidden inline style</div>
<img hidden src="https://example.invalid/hidden-badge.svg">"#,
            60,
        );
        assert_eq!(text, "Visible HTML & text");
        assert_eq!(
            description_text("<!-- no visible content -->", 60),
            "No description."
        );
    }

    #[test]
    fn image_only_markdown_shows_the_filename_without_alt_text() {
        let text = description_text("![](https://example.com/screenshot.png)", 27);
        assert!(text.contains("screenshot.png"), "{text}");
    }

    #[test]
    fn tree_selection_switches_main_file_and_tab_does_not_lose_it() {
        let temp = fixture();
        write(temp.path(), "dir/one.rs", "one");
        write(temp.path(), "dir/two.rs", "two");
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert_eq!(app.selected_file, Some(0));
        app.key(key(KeyCode::Char('j')));
        assert_eq!(app.selected_file, Some(1));
        app.key(key(KeyCode::Char('h')));
        app.key(key(KeyCode::Char('h')));
        assert_eq!(app.tree.visible(&app.collapsed).len(), 1);
        app.key(key(KeyCode::Tab));
        assert!(app.tab == Tab::Description);
        assert_eq!(app.selected_file, Some(1));
        app.key(key(KeyCode::BackTab));
        app.key(key(KeyCode::Char('l')));
        app.key(key(KeyCode::Char('l')));
        assert_eq!(app.selected_file, Some(0));
    }

    #[test]
    fn space_marks_only_the_highlighted_file_and_help_is_modal() {
        let temp = fixture();
        write(temp.path(), "dir/one.rs", "one");
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
        cache_diff(&mut app, 0, Text::from("Diff text"));
        app.key(key(KeyCode::Char(' ')));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(terminal.backend().to_string().contains("[x] one.rs"));
        let body = app.panes.unwrap().body;
        assert_eq!(
            terminal.backend().buffer()[(body.x + 7, body.y + 1)].fg,
            MUTED
        );
        app.key(key(KeyCode::Char(' ')));
        app.key(key(KeyCode::Enter));
        app.key(key(KeyCode::Char(' ')));
        assert!(app.viewed.is_empty());
        app.key(key(KeyCode::Backspace));
        app.key(key(KeyCode::Left));
        app.key(key(KeyCode::Char(' ')));
        assert!(app.viewed.is_empty());

        app.key(key(KeyCode::Char('?')));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        for section in [
            "Panes and tabs",
            "Files",
            "Movement",
            "Stack",
            "Diff search",
            "Mouse",
            "General",
        ] {
            assert!(terminal.backend().to_string().contains(section));
        }
        terminal.backend_mut().resize(80, 10);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let panes = app.panes.unwrap();
        app.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: panes.diff.x,
            row: panes.diff.y,
            modifiers: KeyModifiers::NONE,
        });
        app.key(key(KeyCode::Down));
        assert_eq!(app.help_row, Some(1));
        assert!(app.focus == Focus::Sidebar);
        assert_eq!(app.list.selected(), Some(0));
        assert!(!app.key(key(KeyCode::Esc)));
        assert!(app.help_row.is_none());
    }

    #[test]
    fn arrows_navigate_tree_and_diff_and_control_arrows_switch_focus() {
        let temp = fixture();
        write(temp.path(), "dir/one.rs", "one");
        write(temp.path(), "dir/two.rs", "two");
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let arrow = |code| KeyEvent::new(code, KeyModifiers::NONE);
        app.key(arrow(KeyCode::Down));
        assert_eq!(app.selected_file, Some(1));
        app.key(arrow(KeyCode::Up));
        assert_eq!(app.selected_file, Some(0));
        app.key(arrow(KeyCode::Left));
        assert_eq!(app.list.selected(), Some(0));
        app.key(arrow(KeyCode::Left));
        assert_eq!(app.tree.visible(&app.collapsed).len(), 1);
        app.key(arrow(KeyCode::Right));
        assert_eq!(app.tree.visible(&app.collapsed).len(), 3);

        app.diff_end = 1;
        app.diff_right_edge = 4;
        app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL));
        assert!(app.focus == Focus::Diff);
        app.key(arrow(KeyCode::Down));
        app.key(arrow(KeyCode::Right));
        assert_eq!((app.diff_row, app.diff_col), (1, 4));
        app.key(arrow(KeyCode::Up));
        app.key(arrow(KeyCode::Left));
        assert_eq!((app.diff_row, app.diff_col), (0, 0));
        app.key(KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL));
        assert!(app.focus == Focus::Sidebar);
    }

    #[test]
    fn mouse_clicks_tabs_folders_files_and_focus_and_wheel_scrolls() {
        let temp = fixture();
        for index in 0..12 {
            write(temp.path(), &format!("dir/file-{index:02}.rs"), "new");
        }
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        cache_diff(&mut app, 0, Text::from("diff\n".repeat(16)));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let panes = app.panes.unwrap();
        let mouse = |kind, column, row| MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        let click = |column, row| mouse(MouseEventKind::Down(MouseButton::Left), column, row);
        app.mouse(click(panes.body.x, panes.body.y));
        assert_eq!(app.tree.visible(&app.collapsed).len(), 1);
        app.mouse(click(panes.body.x, panes.body.y));
        assert_eq!(app.tree.visible(&app.collapsed).len(), 13);

        app.mouse(click(panes.diff.x, panes.diff.y));
        assert!(app.focus == Focus::Diff);
        app.mouse(mouse(
            MouseEventKind::ScrollDown,
            panes.diff.x,
            panes.diff.y,
        ));
        assert_eq!(app.diff_row, 3);
        app.mouse(click(panes.tabs.x + 8, panes.tabs.y));
        assert!(app.tab == Tab::Description && app.focus == Focus::Sidebar);
        app.mouse(click(panes.tabs.x, panes.tabs.y));
        assert!(app.tab == Tab::Files);

        app.key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        cache_diff(&mut app, 11, Text::from("diff"));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let offset = app.list.offset();
        assert!(offset > 1);
        app.mouse(click(panes.body.x, panes.body.y));
        assert_eq!(app.selected_file, Some(offset - 1));
    }

    #[test]
    fn description_tab_renders_pr_content_and_keeps_diff_visible() {
        let temp = fixture();
        let pr = serde_json::from_str(r#"{
          "number":42,"title":"Review me","body":"**Description text**\n\nParagraph one\n\nParagraph two\n\nParagraph three\n\nParagraph four\n\nParagraph five\n\n<p>Last paragraph</p>","url":"https://github.com/a/b/pull/42",
          "state":"OPEN","isDraft":false,"author":null,"baseRefName":"main","baseRefOid":"main","headRefName":"topic"
        }"#).unwrap();
        let review = load(temp.path(), None, Some(pr));
        let mut app = App::new(review);
        let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
        cache_diff(&mut app, 0, styled_diff(b"\x1b[92mDiff text\x1b[0m"));
        app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let rows = buffer
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        assert!(rows.iter().any(|line| line.contains("#42 Review me")));
        assert!(rows.iter().any(|line| line.contains("Description text")));
        assert!(rows.iter().any(|line| line.contains("Diff text")));
        assert!(
            rows.iter()
                .any(|line| line.contains("OPEN | Unknown author"))
        );
        assert!(rows.iter().any(|line| line.contains("main <- topic")));
        assert!(!rows.iter().any(|line| line.contains("Last paragraph")));

        app.key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let last_screen = terminal.backend().to_string();
        assert!(last_screen.contains("Last paragraph"));
        assert!(last_screen.contains("Diff text"));
    }

    #[test]
    fn search_navigates_occurrences_and_reveals_files_inside_collapsed_folders() {
        let temp = fixture();
        write(temp.path(), "a/first.rs", "first");
        write(temp.path(), "z/second.rs", "second");
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        cache_diff(&mut app, 0, styled_diff(b"n\x1b[92meed\x1b[0mle needle"));
        let second = format!(
            "{}{}needle\n{}",
            "line\n".repeat(12),
            "x".repeat(48),
            "tail\n".repeat(10)
        );
        cache_diff(&mut app, 1, Text::from(second));
        app.collapsed.insert(PathBuf::from("z"));
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        app.key(key(KeyCode::Char('/')));
        for ch in "needle".chars() {
            app.key(key(KeyCode::Char(ch)));
        }
        app.key(key(KeyCode::Enter));
        assert_eq!(app.search.hit.as_ref().unwrap().bytes, 0..6);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let panes = app.panes.unwrap();
        for offset in 0..6 {
            assert_eq!(
                terminal.backend().buffer()[(panes.diff.x + 1 + offset, panes.diff.y + 1)].bg,
                YELLOW
            );
        }
        app.key(key(KeyCode::Char('n')));
        assert_eq!(app.search.hit.as_ref().unwrap().bytes, 7..13);
        app.key(key(KeyCode::Char('n')));
        assert_eq!(app.selected_file, Some(1));
        assert!(!app.collapsed.contains(Path::new("z")));
        assert_eq!(app.diff_row, 12);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert_eq!(app.diff_col, 5);
        assert_eq!(
            terminal.backend().buffer()[(panes.diff.x + 44, panes.diff.y + 1)].bg,
            YELLOW
        );
        app.key(key(KeyCode::Char('n')));
        assert_eq!(app.selected_file, Some(0));
        assert_eq!(app.search.hit.as_ref().unwrap().bytes, 0..6);
        app.key(key(KeyCode::Char('N')));
        assert_eq!(app.selected_file, Some(1));
        app.key(key(KeyCode::Char('/')));
        app.key(key(KeyCode::Char('q')));
        assert!(!app.key(key(KeyCode::Esc)));
        assert_eq!(app.search.query, "needle");
    }

    #[test]
    fn rename_header_shows_the_origin_and_destination() {
        let temp = fixture();
        std::fs::rename(temp.path().join("edit.rs"), temp.path().join("renamed.rs")).unwrap();
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        cache_diff(&mut app, 0, Text::from("No changes."));
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(
            terminal
                .backend()
                .to_string()
                .contains("edit.rs \u{2192} renamed.rs")
        );
    }

    #[test]
    fn stack_selection_switches_layer_description_and_isolates_review_state() {
        let (_temp, local, stack, prs) = stack_fixture();
        let mut app = App::new(local);
        app.diff_style = DiffStyle::SyntaxBackground;
        app.stack.discovery = StackDiscovery::Ready(Ok(Some(stack)));
        for (index, mut pr) in prs.into_iter().enumerate() {
            if index == 2 {
                pr.head_ref_oid = "a".repeat(40);
            }
            app.stack
                .reviews
                .insert(index + 1, Rc::new(app.review.for_pull_request(pr)));
        }
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let click = |column, row| MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        let mut terminal = Terminal::new(TestBackend::new(51, 15)).unwrap();
        app.key(key(KeyCode::Char(' ')));
        app.search.query = "local search".into();
        cache_diff(&mut app, 0, Text::from("Local diff"));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let panes = app.panes.unwrap();
        let stack_x = panes.tabs.x + panes.tabs.width - 1;
        app.mouse(click(stack_x, panes.tabs.y));
        assert!(app.tab == Tab::Stack);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let screen = terminal.backend().to_string();
        assert!(screen.contains("Local review"));
        assert!(screen.find("#10 lower").unwrap() < screen.find("#3 middle").unwrap());
        assert!(screen.find("#3 middle").unwrap() < screen.find("#8 upper").unwrap());
        assert_eq!(
            terminal.backend().buffer()[(panes.body.x, panes.body.y)].bg,
            SELECTED
        );
        app.key(key(KeyCode::Down));
        assert_eq!(app.stack.list.selected(), Some(1));
        assert_eq!(app.review.pr.as_ref().unwrap().number, 10);
        assert_eq!(app.diff_style, DiffStyle::SyntaxBackground);
        assert!(app.viewed.is_empty() && app.diffs.is_empty() && app.search.query.is_empty());
        cache_diff(&mut app, 0, Text::from("Layer diff"));
        app.key(key(KeyCode::BackTab));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let screen = terminal.backend().to_string();
        assert!(screen.contains("lower.rs") && screen.contains("lower description"));
        app.key(key(KeyCode::Tab));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        app.mouse(click(panes.body.x, panes.body.y + 2));
        assert_eq!(app.review.pr.as_ref().unwrap().number, 3);
        app.key(key(KeyCode::Char('j')));
        assert_eq!(app.stack.list.selected(), Some(3));
        assert!(app.selected_file.is_none());
        app.key(key(KeyCode::BackTab));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let screen = terminal.backend().to_string();
        assert!(screen.contains("upper description") && screen.contains("Missing PR head"));
        app.key(key(KeyCode::Tab));
        app.key(key(KeyCode::Home));
        assert_eq!(app.stack.list.selected(), Some(0));
        assert!(app.viewed.contains(&0));
        assert_eq!(app.review.files[0].path, Path::new("dirty.rs"));
    }

    #[test]
    fn editor_interrupt_reaches_the_child_without_killing_the_review() {
        const ISOLATED: &str = "CODE_REVIEW_TEST_EDITOR_INTERRUPT";
        if env::var_os(ISOLATED).is_none() {
            let output = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tui::tests::editor_interrupt_reaches_the_child_without_killing_the_review",
                ])
                .env(ISOLATED, "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
            return;
        }

        let current_handler = || {
            // SAFETY: sigaction writes the current disposition to a valid output pointer.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                assert_eq!(
                    libc::sigaction(libc::SIGINT, std::ptr::null(), &mut action),
                    0
                );
                action.sa_sigaction
            }
        };
        let previous = current_handler();
        let interrupt = EditorInterrupt::catch().unwrap();
        // SAFETY: Only this isolated test process receives the signal.
        assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
        let status = Command::new("sh")
            .args(["-c", "kill -INT \"$$\"; exit 99"])
            .status()
            .unwrap();
        assert_eq!(status.signal(), Some(libc::SIGINT));
        drop(interrupt);
        assert_eq!(current_handler(), previous);
    }

    #[test]
    fn editor_command_keeps_quoted_arguments_and_the_path_literal() {
        let path = Path::new("/work/file with spaces; no command.rs");
        let command = editor_command(r#"'/my editor' --flag "two words" '$HOME' ;"#, path).unwrap();
        assert_eq!(command.get_program(), "/my editor");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["--flag", "two words", "$HOME", ";", path.to_str().unwrap()]
        );
        assert!(editor_command(" ", path).is_err());
        assert!(editor_command("editor '", path).is_err());
    }

    #[test]
    fn e_opens_a_dismissible_warning_instead_of_launching_for_other_stack_heads() {
        let (_temp, local, stack, prs) = stack_fixture();
        let mut app = App::new(local);
        app.stack.discovery = StackDiscovery::Ready(Ok(Some(stack)));
        app.stack
            .reviews
            .insert(1, Rc::new(app.review.for_pull_request(prs[0].clone())));
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        app.key(key(KeyCode::BackTab));
        app.key(key(KeyCode::Down));
        assert_eq!(app.review.pr.as_ref().unwrap().number, 10);
        cache_diff(&mut app, 0, Text::from("Stack diff"));
        assert!(!app.key(key(KeyCode::Char('e'))));
        assert!(app.editor_request.is_none());
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let screen = terminal.backend().to_string();
        assert!(screen.contains("Editor (Esc / Enter to close)"));
        assert!(screen.contains("This Stack PR is not checked out."));
        assert!(!app.key(key(KeyCode::Esc)));
        assert!(app.editor_notice.is_none());
        assert_eq!(app.review.pr.as_ref().unwrap().number, 10);
    }

    #[test]
    fn gg_matches_home_and_an_intervening_key_cancels_it() {
        let (_temp, local, _, _) = stack_fixture();
        let mut app = App::new(local);
        app.focus = Focus::Diff;
        app.diff_end = 9;
        app.diff_row = 5;
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let g = key(KeyCode::Char('g'));
        app.key_with_browser(g, |_| panic!("g should not launch the browser"));
        assert_eq!(app.diff_row, 5);
        app.key(key(KeyCode::Down));
        app.key(g);
        assert_eq!(app.diff_row, 6);
        app.key(g);
        assert_eq!(app.diff_row, 0);
        app.diff_row = 4;
        app.key(key(KeyCode::Home));
        assert_eq!(app.diff_row, 0);
    }

    fn finish_refresh(app: &mut App) {
        let refresh = app.refresh.as_mut().unwrap();
        let result = refresh
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        sender.send(result).unwrap();
        refresh.receiver = receiver;
        app.update_refresh();
    }

    #[test]
    fn r_reloads_local_scope_with_base_and_remaps_file_state_by_path() {
        let temp = fixture();
        let repo = temp.path();
        let mut app = App::new(load(repo, Some("topic"), None));
        app.base = Some("topic".into());
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let r = key(KeyCode::Char('r'));
        app.key(r);
        finish_refresh(&mut app);
        assert_eq!(app.review.scope, "Branch vs topic");
        assert!(app.review.files.is_empty());

        for path in ["b.rs", "d.rs", "z.rs"] {
            write(repo, path, "untracked\n");
        }
        app.key(r);
        finish_refresh(&mut app);
        assert_eq!(app.review.scope, "Working tree vs HEAD");
        assert_eq!(app.selected_file, Some(0));
        assert_eq!(app.review.files[0].path, Path::new("b.rs"));
        app.viewed.extend([0, 1]);
        cache_diff(&mut app, 0, Text::from("old diff"));
        app.search.query = "old".into();
        app.search.hit = Some(Hit {
            file: 0,
            row: 0,
            bytes: 0..3,
        });
        app.diff_style = DiffStyle::SyntaxBackground;
        std::fs::remove_file(repo.join("d.rs")).unwrap();
        write(repo, "a.rs", "inserted before b\n");
        app.key(r);
        finish_refresh(&mut app);
        assert_eq!(app.selected_file, Some(1));
        assert_eq!(app.review.files[1].path, Path::new("b.rs"));
        assert_eq!(app.viewed, BTreeSet::from([1]));
        assert!(app.diffs.is_empty() && app.search.hit.is_none());
        assert_eq!(app.search.query, "old");
        assert_eq!(app.diff_style, DiffStyle::SyntaxBackground);
    }

    #[test]
    fn stashing_edits_does_not_keep_the_dirty_review_when_pr_history_is_missing() {
        let (temp, _, _, prs) = stack_fixture();
        let repo = temp.path();
        let mut pr = prs[1].clone();
        pr.base_ref_oid = "a".repeat(40);
        pr.base_ref_name = "missing-base".into();
        write(repo, "edit.rs", "fn changed_before_stash() {}\n");
        let mut app = App::new(load(repo, None, Some(pr.clone())));
        assert_eq!(app.review.scope, "Working tree vs HEAD");
        assert!(
            app.review
                .files
                .iter()
                .any(|file| file.path == Path::new("edit.rs"))
        );
        let stash = Command::new("git")
            .current_dir(repo)
            .args(["stash", "push", "--include-untracked"])
            .output()
            .unwrap();
        assert!(stash.status.success(), "{:?}", stash.stderr);
        let diff = Command::new("git")
            .current_dir(repo)
            .args(["diff", "HEAD", "--", "edit.rs"])
            .output()
            .unwrap();
        assert!(diff.status.success() && diff.stdout.is_empty());
        let replacement = load(repo, None, Some(pr.clone()));
        assert!(replacement.diff_error.is_some());
        app.start_refresh(move || Ok(Refreshed::Local(replacement)));
        finish_refresh(&mut app);
        assert!(
            app.review.files.is_empty(),
            "still showing the stashed file list"
        );
        assert!(app.selected_file.is_none() && app.diffs.is_empty());
        assert_eq!(app.review.pr.as_ref().unwrap().url, pr.url);
        let error = app.review.diff_error.as_deref().unwrap();
        assert!(error.contains("PR base 'missing-base'"));
        assert!(error.contains("fetch it or pass --base"));
    }

    #[test]
    fn unavailable_comparisons_keep_the_previous_local_and_stack_reviews() {
        let (temp, local, stack, prs) = stack_fixture();
        std::fs::remove_file(temp.path().join("dirty.rs")).unwrap();
        let mut missing = prs[1].clone();
        missing.base_ref_oid = "a".repeat(40);
        missing.base_ref_name = "missing-base".into();
        missing.title = "New PR title".into();
        let unavailable_local = load(temp.path(), None, Some(missing.clone()));
        let unavailable_stack = local.for_pull_request(missing);
        assert!(unavailable_local.diff_error.is_some());
        assert!(unavailable_stack.diff_error.is_some());
        let local = load(temp.path(), None, Some(prs[1].clone()));
        let mut app = App::new(local);
        let check = |app: &mut App, refreshed, expected: &str| {
            let previous = Rc::clone(&app.review);
            assert!(!previous.files.is_empty());
            cache_diff(app, 0, Text::from("Previous diff"));
            app.viewed.insert(0);
            app.start_refresh(move || Ok(refreshed));
            finish_refresh(app);
            assert!(Rc::ptr_eq(&app.review, &previous));
            assert!(app.diffs.contains_key(&0) && app.viewed.contains(&0));
            let notice = app.action_notice.as_deref().unwrap();
            assert!(notice.contains(expected), "{notice}");
        };
        check(
            &mut app,
            Refreshed::Local(unavailable_local),
            "PR base 'missing-base'",
        );

        let ready = app.review.for_pull_request(prs[1].clone());
        app.stack.reviews.insert(2, Rc::new(ready));
        app.select_stack(2);
        check(
            &mut app,
            Refreshed::Stack(Some(stack), Some(unavailable_stack)),
            "Missing PR base commit",
        );
    }

    #[test]
    fn stack_refresh_remaps_selected_pr_and_ignores_results_after_switching_reviews() {
        let (_temp, local, mut stack, prs) = stack_fixture();
        stack.members.reverse();
        let mut app = App::new(local);
        app.tab = Tab::Stack;
        for (index, pr) in prs.iter().enumerate() {
            app.stack
                .reviews
                .insert(index + 1, Rc::new(app.review.for_pull_request(pr.clone())));
        }
        app.select_stack(1);
        app.viewed.insert(0);
        app.search.query = "query".into();
        let mut refreshed = prs[0].clone();
        refreshed.title = "Refreshed lower PR".into();
        let refreshed = app.review.for_pull_request(refreshed);
        let (sender, receiver) = mpsc::channel();
        app.refresh = Some(Refresh {
            receiver,
            apply: true,
        });
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let r = key(KeyCode::Char('r'));
        app.key(r);
        assert_eq!(
            app.action_notice.as_deref(),
            Some("A refresh is already running.")
        );
        app.key(key(KeyCode::BackTab));
        assert!(app.tab == Tab::Description);
        assert!(app.key(key(KeyCode::Char('q'))));
        app.update_refresh();
        assert_eq!(app.stack.list.selected(), Some(1));
        sender
            .send(Ok(Refreshed::Stack(Some(stack), Some(refreshed))))
            .unwrap();
        app.update_refresh();
        assert!(app.tab == Tab::Description);
        assert_eq!(app.stack.list.selected(), Some(3));
        assert_eq!(app.review.pr.as_ref().unwrap().title, "Refreshed lower PR");
        assert_eq!(app.search.query, "query");
        assert!(app.viewed.contains(&0));
        assert!(!app.stack.reviews.contains_key(&1));

        let (sender, receiver) = mpsc::channel();
        app.refresh = Some(Refresh {
            receiver,
            apply: true,
        });
        sender
            .send(Err(anyhow::anyhow!("GitHub API failed")))
            .unwrap();
        app.update_refresh();
        assert_eq!(
            app.action_notice.as_deref(),
            Some("Cannot refresh review: GitHub API failed")
        );
        assert_eq!(app.stack.list.selected(), Some(3));

        for result in [
            Err(anyhow::anyhow!("late GitHub API failure")),
            Ok(Refreshed::Stack(None, None)),
        ] {
            app.select_stack(3);
            let (sender, receiver) = mpsc::channel();
            app.refresh = Some(Refresh {
                receiver,
                apply: true,
            });
            app.open_tab(Tab::Stack);
            app.key(key(KeyCode::Home));
            assert_eq!(app.stack.list.selected(), Some(0));
            sender.send(result).unwrap();
            app.update_refresh();
            assert_eq!(app.stack.list.selected(), Some(0));
            assert!(app.stack.data().is_some());
            assert!(app.action_notice.is_none());
        }
    }

    #[test]
    fn p_opens_the_pr_for_the_selected_review() {
        let (temp, _, stack, prs) = stack_fixture();
        let local = load(temp.path(), None, Some(prs[1].clone()));
        let mut app = App::new(local);
        app.stack.discovery = StackDiscovery::Ready(Ok(Some(stack)));
        app.stack
            .reviews
            .insert(1, Rc::new(app.review.for_pull_request(prs[0].clone())));
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut opened = Vec::new();
        let mut open = |url: &str| {
            opened.push(url.to_owned());
            Ok(mpsc::channel().1)
        };
        assert!(!app.key_with_browser(key(KeyCode::Char('p')), &mut open));
        app.key(key(KeyCode::BackTab));
        app.key(key(KeyCode::Down));
        assert!(!app.key_with_browser(key(KeyCode::Char('p')), &mut open));
        app.key(key(KeyCode::Home));
        assert!(!app.key_with_browser(key(KeyCode::Char('p')), &mut open));
        assert_eq!(
            opened,
            [
                prs[1].url.as_str(),
                prs[0].url.as_str(),
                prs[1].url.as_str()
            ]
        );
    }

    #[test]
    fn p_reports_a_browser_opener_that_starts_but_exits_unsuccessfully() {
        let (temp, _, _, prs) = stack_fixture();
        let review = load(temp.path(), None, Some(prs[1].clone()));
        let mut app = App::new(review);
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        cache_diff(&mut app, 0, Text::from("Local diff"));
        assert!(!app.key_with_browser(
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
            |url| {
                let mut opener = Command::new("sh");
                opener.args(["-c", "[ \"$#\" = 1 ] || exit 2; exit 3", "opener"]);
                launch_browser(opener, url)
            }
        ));
        let result = app.browser_result.take().unwrap();
        let status = result.recv_timeout(Duration::from_secs(2)).unwrap();
        let (sender, receiver) = mpsc::channel();
        sender.send(status).unwrap();
        app.browser_result = Some(receiver);
        app.update_browser();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(
            terminal
                .backend()
                .to_string()
                .contains("Cannot open PR in browser: browser opener returned exit status: 3")
        );
        assert!(app.browser_result.is_none());
    }

    #[test]
    fn p_without_a_pr_reports_it_without_launching_a_browser() {
        let temp = fixture();
        let review = load(temp.path(), None, None);
        let mut app = App::new(review);
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        cache_diff(&mut app, 0, Text::from("Local diff"));
        assert!(!app.key_with_browser(
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
            |_| {
                panic!("no PR URL should be opened");
            }
        ));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(
            terminal
                .backend()
                .to_string()
                .contains("No GitHub PR for the current review.")
        );
    }

    #[test]
    fn p_distinguishes_gh_lookup_errors_from_a_missing_pr() {
        let temp = fixture();
        for (code, diagnostic, expected) in [
            (
                "1",
                "no pull requests found for branch \"topic\"",
                "No GitHub PR for the current review.",
            ),
            (
                "4",
                "To get started with GitHub CLI, please run: gh auth login",
                "PR lookup failed: gh: To get started with GitHub CLI, please run: gh auth login",
            ),
            (
                "1",
                "HTTP 503: service unavailable",
                "PR lookup failed: gh: HTTP 503: service unavailable",
            ),
        ] {
            let mut review = load(temp.path(), None, None);
            review.pr = failed_pr_lookup(code, diagnostic);
            let mut app = App::new(review);
            let mut terminal = Terminal::new(TestBackend::new(120, 10)).unwrap();
            cache_diff(&mut app, 0, Text::from("Local diff"));
            assert!(!app.key_with_browser(
                KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
                |_| panic!("failed PR lookups should not open a URL"),
            ));
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let screen = terminal.backend().to_string();
            assert!(screen.contains(expected), "{screen}");
        }
    }

    #[test]
    fn stack_discovery_waits_for_first_keyboard_or_mouse_open() {
        let temp = fixture();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        for mouse in [false, true] {
            let review = load(temp.path(), None, None);
            let mut app = App::new(review);
            let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
            cache_diff(&mut app, 0, Text::from("Local diff"));
            terminal.draw(|frame| app.draw(frame)).unwrap();
            assert!(terminal.backend().to_string().contains("Local diff"));
            assert!(matches!(app.stack.discovery, StackDiscovery::NotRequested));
            app.key(key(KeyCode::Tab));
            assert!(app.tab == Tab::Description);
            assert!(matches!(app.stack.discovery, StackDiscovery::NotRequested));
            if mouse {
                let tabs = app.panes.unwrap().tabs;
                app.mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: tabs.right() - 1,
                    row: tabs.y,
                    modifiers: KeyModifiers::NONE,
                });
            } else {
                app.key(key(KeyCode::Tab));
            }
            assert!(app.tab == Tab::Stack);
            let StackDiscovery::Loading(receiver) = &app.stack.discovery else {
                panic!("Stack lookup did not start");
            };
            assert!(
                matches!(receiver.recv_timeout(Duration::from_secs(2)).unwrap(), Err(error) if error.to_string().contains("No associated PR"))
            );
            app.stack.discovery = StackDiscovery::Ready(Ok(None));
            app.key(key(KeyCode::BackTab));
            app.key(key(KeyCode::Tab));
            assert!(matches!(
                app.stack.discovery,
                StackDiscovery::Ready(Ok(None))
            ));
        }
    }

    #[test]
    fn pending_stack_shows_loading_and_completion_preserves_local_review() {
        let (_temp, local, stack, _) = stack_fixture();
        let mut app = App::new(local);
        let (sender, receiver) = mpsc::channel();
        app.stack.discovery = StackDiscovery::Loading(receiver);
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        cache_diff(&mut app, 0, Text::from("Local diff"));
        app.key(key(KeyCode::BackTab));
        app.stack.update();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(
            terminal
                .backend()
                .to_string()
                .contains("Loading GitHub stack")
        );
        app.key(key(KeyCode::Down));
        assert_eq!(app.stack.list.selected(), Some(0));
        assert!(app.key(key(KeyCode::Char('q'))));
        app.key(key(KeyCode::Tab));
        assert!(app.tab == Tab::Files);
        sender.send(Ok(Some(stack))).unwrap();
        app.stack.update();
        assert!(app.tab == Tab::Files);
        assert_eq!(app.review.files[0].path, Path::new("dirty.rs"));
        app.key(key(KeyCode::BackTab));
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(terminal.backend().to_string().contains("#3 middle"));
        assert_eq!(app.stack.list.selected(), Some(0));
    }

    #[test]
    fn stack_absence_and_errors_leave_local_review_selected() {
        let temp = fixture();
        for (discovery, expected) in [
            (Ok(None), "No native GitHub stack"),
            (
                Err(anyhow::anyhow!("HTTP 403")),
                "GitHub stack unavailable:",
            ),
        ] {
            let local = load(temp.path(), None, None);
            let mut app = App::new(local);
            app.stack.discovery = StackDiscovery::Ready(discovery);
            let mut terminal = Terminal::new(TestBackend::new(51, 8)).unwrap();
            app.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
            app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
            assert!(app.tab == Tab::Stack);
            assert_eq!(app.stack.list.selected(), Some(0));
            terminal.draw(|frame| app.draw(frame)).unwrap();
            assert!(terminal.backend().to_string().contains(expected));
        }
    }
}
