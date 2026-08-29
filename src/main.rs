use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[90m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const HIGHLIGHT: &str = "\x1b[1;30;43m";
const BLUE: &str = "\x1b[1;34m";
const VERSION: &str = "0.2.0";
const DEFAULT_BATCH_SIZE: usize = 5;

#[cfg(windows)]
fn enable_ansi_support() {
    use std::os::raw::c_void;
    type Handle = *mut c_void;
    extern "system" {
        fn GetStdHandle(n: u32) -> Handle;
        fn GetConsoleMode(h: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: Handle, mode: u32) -> i32;
    }
    unsafe {
        let h = GetStdHandle((-11i32) as u32);
        if !h.is_null() && h as isize != -1 {
            let mut mode = 0;
            if GetConsoleMode(h, &mut mode) != 0 {
                let _ = SetConsoleMode(h, mode | 4);
            }
        }
    }
}
#[cfg(not(windows))]
fn enable_ansi_support() {}

fn expand_tilde(s: &str) -> PathBuf {
    let s = s.trim().trim_matches('"').trim_matches('\'');
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
            return PathBuf::from(home).join(if s.len() > 1 { &s[2..] } else { "" });
        }
    }
    PathBuf::from(s)
}

#[derive(Clone, Debug)]
struct Cell {
    row: usize,
    col: usize,
    text: String,
}

struct Document {
    path: PathBuf,
    cells: Vec<Cell>,
    rows: usize,
    cols: usize,
    size: u64,
}

impl Document {
    fn load(path_str: &str) -> Result<Self, String> {
        let path = expand_tilde(path_str);
        if !path.exists() {
            return Err(format!("Файл \"{}\" не найден.", path.display()));
        }
        if path.is_dir() {
            return Err(format!(
                "\"{}\" является папкой, а не файлом.",
                path.display()
            ));
        }
        let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (cells, rows, cols) = match ext.as_str() {
            "csv" | "tsv" => load_delimited(&path, ext == "tsv")?,
            "xlsx" | "xls" | "xlsb" | "ods" => load_spreadsheet(&path)?,
            "docx" => load_docx(&path)?,
            _ => load_text(&path)?,
        };
        Ok(Self {
            path,
            cells,
            rows,
            cols,
            size,
        })
    }

    fn print_info(&self) {
        println!("{}{}[ {} ]{}", BOLD, CYAN, self.path.display(), RESET);
        println!(
            "{}Размер:{} {} | {}Строк:{} {} | {}Столбцов:{} {} | {}Ячеек:{} {}",
            DIM,
            RESET,
            format_size(self.size),
            DIM,
            RESET,
            self.rows,
            DIM,
            RESET,
            self.cols,
            DIM,
            RESET,
            self.cells.len()
        );
    }

    fn view(&self, max: usize) {
        println!(
            "\n{}{}[ Содержимое: {} ]{}",
            BOLD,
            CYAN,
            self.path.file_name().unwrap_or_default().to_string_lossy(),
            RESET
        );
        let mut count = 0;
        for cell in &self.cells {
            if max != 0 && count >= max {
                break;
            }
            println!(
                "{}{}{} | {}",
                BLUE,
                coordinate(cell.row, cell.col),
                RESET,
                cell.text
            );
            count += 1;
        }
        if max != 0 && count < self.cells.len() {
            println!(
                "{}... показано {} ячеек из {}. Используйте :p all.{}",
                DIM,
                count,
                self.cells.len(),
                RESET
            );
        }
    }
}

fn load_text(path: &Path) -> Result<(Vec<Cell>, usize, usize), String> {
    let bytes = fs::read(path).map_err(|e| format!("Ошибка чтения файла: {}", e))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut cells = Vec::new();
    for (r, line) in text.lines().enumerate() {
        cells.push(Cell {
            row: r + 1,
            col: 1,
            text: line.to_string(),
        });
    }
    Ok((cells, text.lines().count(), 1))
}

fn load_delimited(path: &Path, tab: bool) -> Result<(Vec<Cell>, usize, usize), String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .delimiter(if tab { b'\t' } else { b',' })
        .from_path(path)
        .map_err(|e| e.to_string())?;
    let mut cells = Vec::new();
    let mut cols = 0;
    for (r, record) in reader.records().enumerate() {
        let record = record.map_err(|e| e.to_string())?;
        cols = cols.max(record.len());
        for (c, value) in record.iter().enumerate() {
            cells.push(Cell {
                row: r + 1,
                col: c + 1,
                text: value.to_string(),
            });
        }
    }
    let rows = cells.iter().map(|x| x.row).max().unwrap_or(0);
    Ok((cells, rows, cols))
}

fn load_spreadsheet(path: &Path) -> Result<(Vec<Cell>, usize, usize), String> {
    let mut workbook =
        open_workbook_auto(path).map_err(|e| format!("Ошибка открытия таблицы: {}", e))?;
    let sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or("В таблице нет листов.")?;
    let range = workbook
        .worksheet_range(&sheet)
        .map_err(|e| e.to_string())?;
    let mut cells = Vec::new();
    let mut cols = 0;
    for (r, row) in range.rows().enumerate() {
        cols = cols.max(row.len());
        for (c, value) in row.iter().enumerate() {
            let text = match value {
                Data::Empty => String::new(),
                _ => value.to_string(),
            };
            cells.push(Cell {
                row: r + 1,
                col: c + 1,
                text,
            });
        }
    }
    Ok((cells, range.height(), cols))
}

fn load_docx(path: &Path) -> Result<(Vec<Cell>, usize, usize), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("Некорректный DOCX: {}", e))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| e.to_string())?
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    let mut reader = XmlReader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut rows: Vec<Vec<String>> = vec![vec![String::new()]];
    let mut buf = Vec::new();
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|e| e.to_string())?
        {
            Event::Start(e) if e.name().as_ref().ends_with(b":t") || e.name().as_ref() == b"t" => {
                if let Event::Text(t) = reader
                    .read_event_into(&mut buf)
                    .map_err(|e| e.to_string())?
                {
                    rows.last_mut()
                        .unwrap()
                        .last_mut()
                        .unwrap()
                        .push_str(&t.unescape().map_err(|e| e.to_string())?);
                }
            }
            Event::Empty(e) if e.name().as_ref().ends_with(b":tab") => {
                rows.last_mut().unwrap().push(String::new())
            }
            Event::End(e) if e.name().as_ref().ends_with(b":tc") => {
                rows.last_mut().unwrap().push(String::new())
            }
            Event::End(e) if e.name().as_ref().ends_with(b":tr") => rows.push(vec![String::new()]),
            Event::End(e) if e.name().as_ref().ends_with(b":p") => {
                rows.last_mut().unwrap().last_mut().unwrap().push('\n')
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    let mut cells = Vec::new();
    let mut cols = 0;
    for (r, row) in rows.iter().enumerate() {
        cols = cols.max(row.len());
        for (c, text) in row.iter().enumerate() {
            let text = text.trim_end_matches('\n').to_string();
            if !text.is_empty() {
                cells.push(Cell {
                    row: r + 1,
                    col: c + 1,
                    text,
                });
            }
        }
    }
    Ok((cells, rows.len(), cols))
}

fn format_size(n: u64) -> String {
    if n < 1024 {
        format!("{} байт", n)
    } else if n < 1024 * 1024 {
        format!("{:.2} КБ", n as f64 / 1024.0)
    } else {
        format!("{:.2} МБ", n as f64 / 1_048_576.0)
    }
}
fn column_name(mut n: usize) -> String {
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    s
}
fn coordinate(row: usize, col: usize) -> String {
    format!("{}{}", column_name(col), row)
}
fn find_matches(text: &str, query: &str, sensitive: bool) -> Vec<(usize, usize)> {
    let hay = if sensitive {
        text.to_string()
    } else {
        text.to_lowercase()
    };
    let needle = if sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = hay[at..].find(&needle) {
        let start = at + p;
        out.push((start, start + needle.len()));
        at = start + needle.len().max(1);
    }
    out
}
fn highlight(text: &str, found: &[(usize, usize)]) -> String {
    let mut out = String::new();
    let mut last = 0;
    for &(s, e) in found {
        if s <= text.len() && e <= text.len() {
            out.push_str(&text[last..s]);
            out.push_str(HIGHLIGHT);
            out.push_str(&text[s..e]);
            out.push_str(RESET);
            last = e;
        }
    }
    out.push_str(&text[last..]);
    out
}

#[derive(Clone)]
struct MatchItem {
    coordinate: String,
    text: String,
    ordinal: usize,
    total: usize,
}
struct SearchSession {
    items: Vec<MatchItem>,
    offset: usize,
    batch: usize,
}
impl SearchSession {
    fn next(&mut self, arg: Option<&str>) {
        if self.offset >= self.items.len() {
            println!("{}больше результатов нет{}", YELLOW, RESET);
            return;
        }
        let n = match arg {
            Some("all") => self.items.len() - self.offset,
            Some(s) => match s.parse::<usize>() {
                Ok(n) if n > 0 => {
                    self.batch = n;
                    n
                }
                _ => {
                    println!("{}Используйте :n <число> или :n all{}", YELLOW, RESET);
                    return;
                }
            },
            None => self.batch,
        };
        let start = self.offset;
        let end = (start + n).min(self.items.len());
        for item in &self.items[start..end] {
            let badge = if item.total > 1 {
                format!(" {}(#{}/{}){}", DIM, item.ordinal, item.total, RESET)
            } else {
                String::new()
            };
            println!(
                "{}{:>8}{} | {}{}",
                BLUE, item.coordinate, RESET, item.text, badge
            );
        }
        self.offset = end;
        println!(
            "{}Показано {}-{} из {}.{}",
            DIM,
            start + 1,
            end,
            self.items.len(),
            RESET
        );
    }
}

#[derive(Clone, Copy)]
struct Selection {
    row_start: usize,
    row_end: usize,
    col_start: usize,
    col_end: usize,
}
fn parse_col(s: &str) -> Option<usize> {
    let mut n = 0;
    for c in s.bytes() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        n = n * 26 + (c.to_ascii_uppercase() - b'A' + 1) as usize;
    }
    Some(n)
}
fn parse_selection(spec: &str, doc: &Document) -> Option<Selection> {
    if spec.eq_ignore_ascii_case("all") {
        return Some(Selection {
            row_start: 1,
            row_end: doc.rows.max(1),
            col_start: 1,
            col_end: doc.cols.max(1),
        });
    }
    let parts: Vec<_> = spec.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    fn cell(s: &str) -> Option<(usize, usize)> {
        let split = s.find(|c: char| c.is_ascii_digit())?;
        Some((s[split..].parse().ok()?, parse_col(&s[..split])?))
    }
    let (r1, c1) = cell(parts[0])?;
    let (r2, c2) = cell(parts[1])?;
    Some(Selection {
        row_start: r1.min(r2),
        row_end: r1.max(r2),
        col_start: c1.min(c2),
        col_end: c1.max(c2),
    })
}
fn collect(doc: &Document, query: &str, sensitive: bool, selection: Selection) -> Vec<MatchItem> {
    let mut out = Vec::new();
    for cell in &doc.cells {
        if cell.row < selection.row_start
            || cell.row > selection.row_end
            || cell.col < selection.col_start
            || cell.col > selection.col_end
        {
            continue;
        }
        let found = find_matches(&cell.text, query, sensitive);
        for (i, &(s, e)) in found.iter().enumerate() {
            out.push(MatchItem {
                coordinate: coordinate(cell.row, cell.col),
                text: highlight(&cell.text, &[(s, e)]),
                ordinal: i + 1,
                total: found.len(),
            });
        }
    }
    out
}
fn search(
    doc: &Document,
    query: &str,
    sensitive: bool,
    selection: Selection,
    batch: Option<usize>,
) -> Option<SearchSession> {
    let query = query.trim();
    if query.is_empty() {
        println!("{}Запрос не может быть пустым.{}", RED, RESET);
        return None;
    }
    let items = collect(doc, query, sensitive, selection);
    if items.is_empty() {
        println!(
            "{}По запросу \"{}\" ничего не найдено.{}",
            YELLOW, query, RESET
        );
        return None;
    }
    let n = batch.unwrap_or(items.len()).min(items.len());
    println!(
        "{}{}Найдено {} совпадений{}",
        BOLD,
        GREEN,
        items.len(),
        RESET
    );
    let mut session = SearchSession {
        items,
        offset: 0,
        batch: batch.unwrap_or(DEFAULT_BATCH_SIZE),
    };
    session.next(Some(&n.to_string()));
    Some(session)
}
fn parse_query(input: &str, default: Option<usize>) -> (String, Option<usize>) {
    if let Some(p) = input.rfind(":s ") {
        let spec = input[p + 3..].trim();
        if spec.eq_ignore_ascii_case("all") {
            return (input[..p].trim().into(), None);
        }
        if let Ok(n) = spec.parse() {
            return (input[..p].trim().into(), Some(n));
        }
    }
    (input.trim().into(), default)
}

fn print_help() {
    println!("{}{}tut-search v{}{}\nПоддерживаются текст, CSV/TSV, DOCX, XLSX и XLS. Таблицы и документы ищутся по всем ячейкам.\n", BOLD, CYAN, VERSION, RESET);
    println!("Использование: tut-search <файл> [запрос] [--help|-h]\nКоманды: :n/:next [N|all]  следующая страница; :s N|all  размер страницы; :c  регистр; :p [N|all]  просмотр; :r или :range <A1:C10|all>  диапазон; :rows N-M  строки; :cols A-D  столбцы; :o <файл>  открыть; :i  информация; :h  помощь; :q  выход.");
}

fn main() {
    enable_ansi_support();
    let args: Vec<String> = env::args().collect();
    if args
        .iter()
        .any(|x| x == "-h" || x == "--help" || x == "help")
    {
        print_help();
        return;
    }
    if args.iter().any(|x| x == "-v" || x == "--version") {
        println!("tut-search v{}", VERSION);
        return;
    }
    let (path, initial) = if args.len() > 1 {
        (
            args[1].clone(),
            if args.len() > 2 {
                Some(args[2..].join(" "))
            } else {
                None
            },
        )
    } else {
        print!("Введите путь к файлу: ");
        let _ = io::stdout().flush();
        let mut s = String::new();
        io::stdin().read_line(&mut s).unwrap();
        (s.trim().into(), None)
    };
    let mut doc = match Document::load(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}Ошибка: {}{}", RED, e, RESET);
            std::process::exit(1);
        }
    };
    doc.print_info();
    let mut sensitive = false;
    let mut selection = Selection {
        row_start: 1,
        row_end: doc.rows.max(1),
        col_start: 1,
        col_end: doc.cols.max(1),
    };
    let mut default_batch = Some(DEFAULT_BATCH_SIZE);
    let mut session = initial.and_then(|q| {
        let (q, n) = parse_query(&q, default_batch);
        search(&doc, &q, sensitive, selection, n)
    });
    let stdin = io::stdin();
    let mut input = String::new();
    loop {
        print!(
            "{}{} > {}",
            CYAN,
            doc.path.file_name().unwrap_or_default().to_string_lossy(),
            RESET
        );
        let _ = io::stdout().flush();
        input.clear();
        if stdin.lock().read_line(&mut input).is_err() || input.is_empty() {
            break;
        }
        let s = input.trim();
        if s.is_empty() {
            continue;
        }
        if s == ":q" || s == ":exit" {
            break;
        } else if s == ":h" || s == ":help" || s == "?" {
            print_help();
        } else if s == ":i" || s == ":info" {
            doc.print_info();
        } else if s == ":c" || s == ":case" {
            sensitive = !sensitive;
            println!(
                "Учет регистра: {}",
                if sensitive {
                    "включен"
                } else {
                    "выключен"
                }
            );
        } else if s == ":n" || s == ":next" {
            if let Some(x) = &mut session {
                x.next(None);
            }
        } else if s.starts_with(":n ") || s.starts_with(":next ") {
            if let Some(x) = &mut session {
                x.next(Some(s.split_whitespace().nth(1).unwrap()));
            }
        } else if s.starts_with(":s ") {
            let spec = s[3..].trim();
            default_batch = if spec.eq_ignore_ascii_case("all") {
                None
            } else {
                spec.parse::<usize>().ok().filter(|n| *n > 0)
            };
            println!("Размер страницы обновлен.");
        } else if s.starts_with(":range ") || s.starts_with(":r ") {
            if let Some(x) = parse_selection(s.split_whitespace().nth(1).unwrap(), &doc) {
                selection = x;
                println!(
                    "Диапазон поиска обновлен: {}:{}-{}:{}",
                    column_name(x.col_start),
                    x.row_start,
                    column_name(x.col_end),
                    x.row_end
                );
            } else {
                println!(
                    "{}Используйте :range A1:C10 или :range all{}",
                    YELLOW, RESET
                );
            }
        } else if s.starts_with(":rows ") {
            let p: Vec<_> = s[6..].split('-').collect();
            if p.len() == 2 {
                if let (Ok(a), Ok(b)) = (p[0].parse::<usize>(), p[1].parse::<usize>()) {
                    selection.row_start = a.min(b);
                    selection.row_end = a.max(b);
                }
            }
        } else if s.starts_with(":cols ") {
            let p: Vec<_> = s[6..].split('-').collect();
            if p.len() == 2 {
                if let (Some(a), Some(b)) = (parse_col(p[0]), parse_col(p[1])) {
                    selection.col_start = a.min(b);
                    selection.col_end = a.max(b);
                }
            }
        } else if s.starts_with(":p") {
            let n = s
                .split_whitespace()
                .nth(1)
                .and_then(|x| x.parse().ok())
                .unwrap_or(30);
            doc.view(if s.contains("all") { 0 } else { n });
        } else if s.starts_with(":o ") || s.starts_with(":open ") {
            if let Ok(new_doc) = Document::load(s.split_once(' ').unwrap().1) {
                doc = new_doc;
                selection = Selection {
                    row_start: 1,
                    row_end: doc.rows.max(1),
                    col_start: 1,
                    col_end: doc.cols.max(1),
                };
                session = None;
                doc.print_info();
            }
        } else {
            let (q, n) = parse_query(s, default_batch);
            session = search(&doc, &q, sensitive, selection, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_support_excel_columns() {
        assert_eq!(coordinate(4, 28), "AB4");
    }
    #[test]
    fn selection_parses_range() {
        let d = Document {
            path: PathBuf::new(),
            cells: vec![],
            rows: 5,
            cols: 5,
            size: 0,
        };
        let s = parse_selection("B2:D4", &d).unwrap();
        assert_eq!(
            (s.row_start, s.row_end, s.col_start, s.col_end),
            (2, 4, 2, 4)
        );
    }
}
