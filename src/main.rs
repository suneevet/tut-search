use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

// ANSI Цвета для красивого вывода в терминале
const COLOR_RESET: &str = "\x1b[0m";
const COLOR_BOLD: &str = "\x1b[1m";
const COLOR_DIM: &str = "\x1b[90m";
const COLOR_CYAN: &str = "\x1b[36m";
const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_YELLOW: &str = "\x1b[33m";
const COLOR_RED: &str = "\x1b[31m";
const COLOR_HIGHLIGHT: &str = "\x1b[1;30;43m"; // Черный текст на желтом фоне
const COLOR_LINE_NUM: &str = "\x1b[1;34m";    // Синий жирный для номеров строк

const VERSION: &str = "0.1.0";
const DEFAULT_BATCH_SIZE: usize = 5;

/// Включаем поддержку ANSI escape-кодов для Windows
#[cfg(windows)]
fn enable_ansi_support() {
    use std::os::raw::c_void;
    type Handle = *mut c_void;
    type Dword = u32;
    type Bool = i32;

    const STD_OUTPUT_HANDLE: Dword = -11i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: Dword = 0x0004;

    extern "system" {
        fn GetStdHandle(nStdHandle: Dword) -> Handle;
        fn GetConsoleMode(hConsoleHandle: Handle, lpMode: *mut Dword) -> Bool;
        fn SetConsoleMode(hConsoleHandle: Handle, dwMode: Dword) -> Bool;
    }

    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if !handle.is_null() && handle as isize != -1 {
            let mut mode: Dword = 0;
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

#[cfg(not(windows))]
fn enable_ansi_support() {}

fn expand_tilde(path_str: &str) -> PathBuf {
    let clean = path_str.trim().trim_matches('"').trim_matches('\'');
    if clean.starts_with("~/") || clean.starts_with("~\\") || clean == "~" {
        if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
            let rest = if clean.len() > 1 { &clean[2..] } else { "" };
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(clean)
}

/// Структура для хранения загруженного текстового файла
struct TextDocument {
    path: PathBuf,
    lines: Vec<String>,
    total_chars: usize,
    total_words: usize,
    file_size_bytes: u64,
}

impl TextDocument {
    fn load_from_file(path_str: &str) -> Result<Self, String> {
        let path = expand_tilde(path_str);

        if !path.exists() {
            return Err(format!("Файл \"{}\" не найден.", path.display()));
        }

        if path.is_dir() {
            return Err(format!("\"{}\" является папкой, а не файлом.", path.display()));
        }

        // Проверка расширения .txt
        if let Some(ext) = path.extension() {
            if ext.to_string_lossy().to_lowercase() != "txt" {
                println!(
                    "{}Внимание: файл не имеет расширения .txt (расширение: .{}), открываем как текст...{}",
                    COLOR_YELLOW,
                    ext.to_string_lossy(),
                    COLOR_RESET
                );
            }
        } else {
            println!(
                "{}Внимание: файл не имеет расширения, открываем как текст...{}",
                COLOR_YELLOW, COLOR_RESET
            );
        }

        let metadata = fs::metadata(&path).map_err(|e| format!("Ошибка чтения метаданных: {}", e))?;
        let file_size_bytes = metadata.len();

        let raw_bytes = fs::read(&path).map_err(|e| format!("Ошибка чтения файла: {}", e))?;
        let content = String::from_utf8_lossy(&raw_bytes);

        let mut lines = Vec::new();
        let mut total_chars = 0;
        let mut total_words = 0;

        for line in content.lines() {
            total_chars += line.chars().count();
            total_words += line.split_whitespace().count();
            lines.push(line.to_string());
        }

        Ok(TextDocument {
            path,
            lines,
            total_chars,
            total_words,
            file_size_bytes,
        })
    }

    fn print_info(&self) {
        println!("{}", "=".repeat(65));
        println!(
            "{}{}📂 Файл:{} {}{}{}",
            COLOR_BOLD, COLOR_CYAN, COLOR_RESET, COLOR_BOLD, self.path.display(), COLOR_RESET
        );
        println!(
            "{}Размер:{} {} | {}Строк:{} {} | {}Слов:{} {} | {}Символов:{} {}",
            COLOR_DIM,
            COLOR_RESET,
            format_file_size(self.file_size_bytes),
            COLOR_DIM,
            COLOR_RESET,
            self.lines.len(),
            COLOR_DIM,
            COLOR_RESET,
            self.total_words,
            COLOR_DIM,
            COLOR_RESET,
            self.total_chars
        );
        println!("{}", "=".repeat(65));
    }

    fn view_content(&self, max_lines: usize) {
        println!(
            "\n{}{}[ Содержимое файла: {} ]{}",
            COLOR_BOLD,
            COLOR_CYAN,
            self.path.file_name().unwrap_or_default().to_string_lossy(),
            COLOR_RESET
        );
        let limit = if max_lines == 0 || max_lines >= self.lines.len() {
            self.lines.len()
        } else {
            max_lines
        };

        for (idx, line) in self.lines.iter().take(limit).enumerate() {
            println!("{}{:>5} |{} {}", COLOR_LINE_NUM, idx + 1, COLOR_RESET, line);
        }

        if limit < self.lines.len() {
            println!(
                "{}... показано первых {} строк из {}. Используйте :p all для полного просмотра.{}",
                COLOR_DIM,
                limit,
                self.lines.len(),
                COLOR_RESET
            );
        }
        println!();
    }
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} байт", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.2} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} МБ", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Поиск всех вхождений подстроки в строку с учетом или без учета регистра
fn find_all_matches(line: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    if query.is_empty() || line.is_empty() {
        return matches;
    }

    if case_sensitive {
        let mut start = 0;
        while start < line.len() {
            if let Some(pos) = line[start..].find(query) {
                let match_start = start + pos;
                let match_end = match_start + query.len();
                matches.push((match_start, match_end));
                start = match_start + query.len().max(1);
            } else {
                break;
            }
        }
    } else {
        let lower_line = line.to_lowercase();
        let lower_query = query.to_lowercase();

        if lower_line.len() == line.len() {
            let mut start = 0;
            while start < lower_line.len() {
                if let Some(pos) = lower_line[start..].find(&lower_query) {
                    let match_start = start + pos;
                    let match_end = match_start + lower_query.len();
                    matches.push((match_start, match_end));
                    start = match_start + lower_query.len().max(1);
                } else {
                    break;
                }
            }
        } else {
            // Надежный алгоритм по символам для нетипичных Unicode соответствий
            let line_chars: Vec<(usize, char)> = line.char_indices().collect();
            let query_lower_chars: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
            let line_lower_chars: Vec<char> = line.chars().flat_map(|c| c.to_lowercase()).collect();
            let q_len = query_lower_chars.len();

            if q_len <= line_lower_chars.len() && q_len > 0 {
                for i in 0..=(line_lower_chars.len() - q_len) {
                    if line_lower_chars[i..i + q_len] == query_lower_chars[..] {
                        if i < line_chars.len() {
                            let start_byte = line_chars[i].0;
                            let end_byte = if i + q_len < line_chars.len() {
                                line_chars[i + q_len].0
                            } else {
                                line.len()
                            };
                            matches.push((start_byte, end_byte));
                        }
                    }
                }
            }
        }
    }

    matches
}

fn safe_char_floor(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while !s.is_char_boundary(idx) {
        if idx == 0 {
            break;
        }
        idx -= 1;
    }
    idx
}

fn safe_char_ceil(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

/// Подсветка всех совпадений в строке
fn highlight_matches(line: &str, matches: &[(usize, usize)]) -> String {
    if matches.is_empty() {
        return line.to_string();
    }

    let mut result = String::new();
    let mut last_idx = 0;

    for &(start, end) in matches {
        if start > last_idx && start <= line.len() {
            result.push_str(&line[last_idx..start]);
        }
        if start <= line.len() && end <= line.len() && start < end {
            result.push_str(COLOR_HIGHLIGHT);
            result.push_str(&line[start..end]);
            result.push_str(COLOR_RESET);
            last_idx = end;
        }
    }

    if last_idx < line.len() {
        result.push_str(&line[last_idx..]);
    }

    result
}

/// Отдельный элемент найденного совпадения
#[derive(Clone)]
struct MatchItem {
    line_num: usize,
    formatted_snippet: String,
    match_num_in_line: usize,
    total_in_line: usize,
}

/// Сессия поиска с поддержкой постраничной пагинации (:n / :next)
struct SearchSession {
    items: Vec<MatchItem>,
    current_offset: usize,
    last_batch_size: usize,
}

impl SearchSession {
    fn new(
        items: Vec<MatchItem>,
        initial_batch_size: usize,
    ) -> Self {
        SearchSession {
            items,
            current_offset: 0,
            last_batch_size: initial_batch_size,
        }
    }

    fn show_next(&mut self, requested_arg: Option<&str>) {
        if self.current_offset >= self.items.len() {
            println!("{}больше результатов нет{}", COLOR_YELLOW, COLOR_RESET);
            return;
        }

        let batch_size = match requested_arg {
            Some(s) if s.eq_ignore_ascii_case("all") => self.items.len() - self.current_offset,
            Some(s) => match s.parse::<usize>() {
                Ok(n) if n > 0 => {
                    self.last_batch_size = n;
                    n
                }
                _ => {
                    println!(
                        "{}Некорректное число. Используйте :n <число> или :n all{}",
                        COLOR_YELLOW, COLOR_RESET
                    );
                    return;
                }
            },
            None => self.last_batch_size,
        };

        let remaining = self.items.len() - self.current_offset;
        let count_to_show = batch_size.min(remaining);
        let start_idx = self.current_offset;
        let end_idx = start_idx + count_to_show;

        println!();
        println!("{}", "-".repeat(65));
        println!(
            "{}{}🔍 Следующие результаты:{} показано {}-{} из {} (осталось {})",
            COLOR_BOLD,
            COLOR_GREEN,
            COLOR_RESET,
            start_idx + 1,
            end_idx,
            self.items.len(),
            self.items.len() - end_idx
        );
        println!("{}", "-".repeat(65));

        for idx in start_idx..end_idx {
            let item = &self.items[idx];
            let badge = if item.total_in_line > 1 {
                format!(
                    " {}(#{}/{}){}",
                    COLOR_DIM, item.match_num_in_line, item.total_in_line, COLOR_RESET
                )
            } else {
                String::new()
            };
            println!(
                "{}{:>5}:{} {}{}",
                COLOR_LINE_NUM, item.line_num, COLOR_RESET, item.formatted_snippet, badge
            );
        }

        self.current_offset = end_idx;
        println!("{}", "-".repeat(65));

        if self.current_offset < self.items.len() {
            println!(
                "{}Осталось {} совпадений. Введите {}:n{} для следующей порции.{}",
                COLOR_DIM,
                self.items.len() - self.current_offset,
                COLOR_YELLOW,
                COLOR_DIM,
                COLOR_RESET
            );
        } else {
            println!("{}Все результаты показаны.{}", COLOR_DIM, COLOR_RESET);
        }
        println!();
    }
}

/// Создание фрагментов совпадений для документа
fn collect_search_items(
    doc: &TextDocument,
    query: &str,
    case_sensitive: bool,
) -> Vec<MatchItem> {
    let mut items = Vec::new();
    let context_bytes = 40;

    for (line_idx, line) in doc.lines.iter().enumerate() {
        let line_matches = find_all_matches(line, query, case_sensitive);
        let total_in_line = line_matches.len();

        if total_in_line == 0 {
            continue;
        }

        if line.len() <= 250 && total_in_line == 1 {
            // Короткая строка с одним совпадением
            let formatted = highlight_matches(line, &line_matches);
            items.push(MatchItem {
                line_num: line_idx + 1,
                formatted_snippet: formatted,
                match_num_in_line: 1,
                total_in_line: 1,
            });
        } else {
            // Формируем аккуратный фрагмент для каждого совпадения
            for (m_idx, &(start, end)) in line_matches.iter().enumerate() {
                let snippet = if line.len() <= 250 {
                    highlight_matches(line, &[(start, end)])
                } else {
                    let before_start = start.saturating_sub(context_bytes);
                    let safe_before = safe_char_floor(line, before_start);
                    let prefix = if safe_before > 0 { "..." } else { "" };

                    let after_end = end + context_bytes;
                    let safe_after = safe_char_ceil(line, after_end);
                    let suffix = if safe_after < line.len() { "..." } else { "" };

                    let slice_before = &line[safe_before..start];
                    let slice_match = &line[start..end];
                    let slice_after = &line[end..safe_after];

                    format!(
                        "{}{}{}{}{}{}{}",
                        prefix,
                        slice_before,
                        COLOR_HIGHLIGHT,
                        slice_match,
                        COLOR_RESET,
                        slice_after,
                        suffix
                    )
                };

                items.push(MatchItem {
                    line_num: line_idx + 1,
                    formatted_snippet: snippet,
                    match_num_in_line: m_idx + 1,
                    total_in_line,
                });
            }
        }
    }

    items
}

/// Выполнение нового поиска с созданием сессии
fn start_search(
    doc: &TextDocument,
    query: &str,
    case_sensitive: bool,
    batch_limit: Option<usize>,
) -> Option<SearchSession> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        println!("{}Запрос для поиска не может быть пустым.{}", COLOR_RED, COLOR_RESET);
        return None;
    }

    let items = collect_search_items(doc, trimmed, case_sensitive);
    let total_matches = items.len();

    println!();
    println!("{}", "-".repeat(65));
    if total_matches == 0 {
        println!(
            "{}❌ По запросу \"{}\" ничего не найдено.{} (регистр: {})",
            COLOR_YELLOW,
            trimmed,
            COLOR_RESET,
            if case_sensitive { "с учетом" } else { "без учета" }
        );
        println!("{}", "-".repeat(65));
        println!();
        return None;
    }

    let batch_size = match batch_limit {
        Some(n) if n > 0 => n,
        _ => total_matches, // если None (all), показываем все
    };

    let count_to_show = batch_size.min(total_matches);

    println!(
        "{}{}🔍 Результаты поиска:{} найдено {}{}{} (показано {}{}{}) (регистр: {})",
        COLOR_BOLD,
        COLOR_GREEN,
        COLOR_RESET,
        COLOR_BOLD,
        total_matches,
        COLOR_RESET,
        COLOR_BOLD,
        count_to_show,
        COLOR_RESET,
        if case_sensitive { "с учетом" } else { "без учета" }
    );
    println!("{}", "-".repeat(65));

    for idx in 0..count_to_show {
        let item = &items[idx];
        let badge = if item.total_in_line > 1 {
            format!(
                " {}(#{}/{}){}",
                COLOR_DIM, item.match_num_in_line, item.total_in_line, COLOR_RESET
            )
        } else {
            String::new()
        };
        println!(
            "{}{:>5}:{} {}{}",
            COLOR_LINE_NUM, item.line_num, COLOR_RESET, item.formatted_snippet, badge
        );
    }
    println!("{}", "-".repeat(65));

    let mut session = SearchSession::new(
        items,
        batch_size,
    );
    session.current_offset = count_to_show;

    if count_to_show < total_matches {
        println!(
            "{}Осталось {} совпадений. Введите {}:n{} для следующей порции.{}",
            COLOR_DIM,
            total_matches - count_to_show,
            COLOR_YELLOW,
            COLOR_DIM,
            COLOR_RESET
        );
    } else {
        println!("{}Все результаты показаны.{}", COLOR_DIM, COLOR_RESET);
    }
    println!();

    Some(session)
}

/// Разбор поискового запроса с возможным модификатором :s <число|all>
fn parse_query_and_limit(
    input: &str,
    default_limit: Option<usize>,
) -> (String, Option<usize>) {
    let trimmed = input.trim();

    if let Some(pos) = trimmed.rfind(":s ") {
        let before = trimmed[..pos].trim();
        let spec = trimmed[pos + 3..].trim();

        if spec.eq_ignore_ascii_case("all") {
            return (before.to_string(), None);
        } else if let Ok(n) = spec.parse::<usize>() {
            return (before.to_string(), Some(n));
        }
    }

    (trimmed.to_string(), default_limit)
}

fn print_cli_help() {
    println!(
        "{}{}tut-search v{}{}\nБыстрая CLI-утилита для открытия .txt файлов и поиска текста\n",
        COLOR_BOLD, COLOR_CYAN, VERSION, COLOR_RESET
    );
    println!("{}{}ИСПОЛЬЗОВАНИЕ:{}", COLOR_BOLD, COLOR_YELLOW, COLOR_RESET);
    println!("    tutSearch <путь_к_файлу.txt> [поисковый_запрос] [параметры]");
    println!("    tut-search <путь_к_файлу.txt> [поисковый_запрос] [параметры]\n");

    println!("{}{}АРГУМЕНТЫ:{}", COLOR_BOLD, COLOR_YELLOW, COLOR_RESET);
    println!("    {}<путь_к_файлу.txt>{}   Путь к текстовому файлу (поддерживается путь с ~)", COLOR_GREEN, COLOR_RESET);
    println!("    {}[поисковый_запрос]{}   (Опционально) Текст для мгновенного поиска\n", COLOR_GREEN, COLOR_RESET);

    println!("{}{}ФЛАГИ:{}", COLOR_BOLD, COLOR_YELLOW, COLOR_RESET);
    println!("    {}-h, --help{}           Показать эту справку и выйти", COLOR_YELLOW, COLOR_RESET);
    println!("    {}-v, --version{}        Показать версию программы\n", COLOR_YELLOW, COLOR_RESET);

    println!("{}{}КОМАНДЫ В ИНТЕРАКТИВНОМ РЕЖИМЕ:{}", COLOR_BOLD, COLOR_YELLOW, COLOR_RESET);
    println!("    {}<текст>{}              Поиск текста (порция по умолчанию: {})", COLOR_CYAN, COLOR_RESET, DEFAULT_BATCH_SIZE);
    println!("    {}<текст> :s <число>{}   Поиск текста с указанием размера первой порции", COLOR_CYAN, COLOR_RESET);
    println!("    {}<текст> :s all{}       Поиск текста с показом ВСЕХ найденных совпадений сразу", COLOR_CYAN, COLOR_RESET);
    println!("    {}:n, :next{}            Показать следующую порцию результатов поиска", COLOR_GREEN, COLOR_RESET);
    println!("    {}:n <число>{}           Показать следующие <число> результатов (напр. :n 3)", COLOR_GREEN, COLOR_RESET);
    println!("    {}:n all{}               Показать все оставшиеся результаты сразу", COLOR_GREEN, COLOR_RESET);
    println!("    {}:s <число|all>{}       Установить размер порции по умолчанию (напр. ':s 10')", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:c, :case{}            Переключить учет регистра (ВКЛ / ВЫКЛ)", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:p [число|all]{}       Просмотр строк файла (напр. ':p 50' или ':p all')", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:i, :info{}            Информация и статистика по текущему файлу", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:o <путь>{}            Открыть другой файл", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:h, :help, ?{}         Показать справку по командам", COLOR_YELLOW, COLOR_RESET);
    println!("    {}:q, :exit{}            Выход из программы\n", COLOR_YELLOW, COLOR_RESET);

    println!("{}{}ПРИМЕРЫ:{}", COLOR_BOLD, COLOR_YELLOW, COLOR_RESET);
    println!("    tutSearch ~/Documents/jopa/ya_pi.txt");
    println!("    tutSearch ~/Documents/jopa/ya_pi.txt \"ааа\"");
    println!("    tutSearch ~/Documents/jopa/ya_pi.txt \"ааа :s 10\"");
    println!("    tutSearch ~/Documents/jopa/ya_pi.txt \"ааа :s all\"");
}

fn print_help(current_batch: Option<usize>) {
    let limit_str = match current_batch {
        Some(n) => format!("{}", n),
        None => "все (без пагинации)".to_string(),
    };

    println!("\n{}{}[ Доступные команды ]{}", COLOR_BOLD, COLOR_CYAN, COLOR_RESET);
    println!("  {}:q{} или {}:exit{}          — выход из программы", COLOR_YELLOW, COLOR_RESET, COLOR_YELLOW, COLOR_RESET);
    println!("  {}:n{} или {}:next{}          — показать следующую порцию результатов (предыдущий batch)", COLOR_GREEN, COLOR_RESET, COLOR_GREEN, COLOR_RESET);
    println!("  {}:n <число>{} или {}:next 3{} — показать следующие N результатов", COLOR_GREEN, COLOR_RESET, COLOR_GREEN, COLOR_RESET);
    println!("  {}:n all{} или {}:next all{}   — показать все оставшиеся результаты сразу", COLOR_GREEN, COLOR_RESET, COLOR_GREEN, COLOR_RESET);
    println!("  {}:p{} [число|all]       — просмотр строк файла (например: :p 50 или :p all)", COLOR_YELLOW, COLOR_RESET);
    println!("  {}:s{} <число|all>       — изменить размер порции по умолчанию (сейчас: {})", COLOR_YELLOW, COLOR_RESET, limit_str);
    println!("  {}:c{}                   — переключить учет регистра (ВКЛ / ВЫКЛ)", COLOR_YELLOW, COLOR_RESET);
    println!("  {}:i{} или {}:info{}       — информация и статистика по текущему файлу", COLOR_YELLOW, COLOR_RESET, COLOR_YELLOW, COLOR_RESET);
    println!("  {}:o <путь>{}            — открыть другой файл", COLOR_YELLOW, COLOR_RESET);
    println!("  {}:h{} или {}:help{}       — показать эту справку", COLOR_YELLOW, COLOR_RESET, COLOR_YELLOW, COLOR_RESET);
    println!("  {}<текст>{}                — поиск с порцией по умолчанию", COLOR_CYAN, COLOR_RESET);
    println!("  {}<текст> :s <число>{}     — поиск с указанием размера порции (напр. 'привет :s 10')", COLOR_CYAN, COLOR_RESET);
    println!("  {}<текст> :s all{}         — поиск с показом ВСЕХ совпадений", COLOR_CYAN, COLOR_RESET);
    println!();
}

fn print_banner() {
    println!(
        "{}{}",
        COLOR_CYAN,
        r#"
  _____     _      ____                      _     
 |_   _|   | |_   / ___|  ___  __ _ _ __ ___| |__  
   | | _  _| __|  \___ \ / _ \/ _` | '__/ __| '_ \ 
   | || || | |_    ___) |  __/ (_| | | | (__| | | |
   |_| \_,_|\__|  |____/ \___|\__,_|_|  \___|_| |_|
"#
    );
    println!("   Инструмент для открытия и поиска текста в .txt файлах");
    println!("   Версия {} (Rust){}\n", VERSION, COLOR_RESET);
}

fn interactive_loop(mut doc: TextDocument, mut case_sensitive: bool, mut search_session: Option<SearchSession>) {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut default_batch: Option<usize> = Some(DEFAULT_BATCH_SIZE);

    println!(
        "{}Введите поисковый запрос или команду ({}:h{} для помощи):{}",
        COLOR_BOLD, COLOR_YELLOW, COLOR_BOLD, COLOR_RESET
    );

    loop {
        let case_status = if case_sensitive {
            format!("{}[Регистр: Вкл]{}", COLOR_YELLOW, COLOR_RESET)
        } else {
            format!("{}[Регистр: Выкл]{}", COLOR_DIM, COLOR_RESET)
        };

        let batch_status = match default_batch {
            Some(n) => format!("{}[Порция: {}]{}", COLOR_CYAN, n, COLOR_RESET),
            None => format!("{}[Порция: все]{}", COLOR_DIM, COLOR_RESET),
        };

        print!(
            "{}{}{} {} {} > ",
            COLOR_BOLD,
            COLOR_CYAN,
            doc.path.file_name().unwrap_or_default().to_string_lossy(),
            case_status,
            batch_status
        );
        let _ = io::stdout().flush();

        let mut input = String::new();
        if reader.read_line(&mut input).is_err() || input.is_empty() {
            println!("\nДо свидания!");
            break;
        }

        let trimmed = input.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed.eq_ignore_ascii_case(":q")
            || trimmed.eq_ignore_ascii_case(":exit")
            || trimmed.eq_ignore_ascii_case("exit")
            || trimmed.eq_ignore_ascii_case("quit")
        {
            println!("{}Выход из программы. Хорошего дня!{}", COLOR_GREEN, COLOR_RESET);
            break;
        } else if trimmed.eq_ignore_ascii_case(":h")
            || trimmed.eq_ignore_ascii_case(":help")
            || trimmed == "?"
        {
            print_help(default_batch);
        } else if trimmed.eq_ignore_ascii_case(":i") || trimmed.eq_ignore_ascii_case(":info") {
            doc.print_info();
        } else if trimmed.eq_ignore_ascii_case(":c") || trimmed.eq_ignore_ascii_case(":case") {
            case_sensitive = !case_sensitive;
            println!(
                "{}Учет регистра: {}{}",
                COLOR_BOLD,
                if case_sensitive {
                    format!("{}ВКЛЮЧЕН{}", COLOR_GREEN, COLOR_RESET)
                } else {
                    format!("{}ВЫКЛЮЧЕН (без учета регистра){}", COLOR_YELLOW, COLOR_RESET)
                },
                COLOR_RESET
            );
        } else if trimmed.eq_ignore_ascii_case(":n") || trimmed.eq_ignore_ascii_case(":next") {
            match &mut search_session {
                Some(session) => session.show_next(None),
                None => {
                    println!("{}больше результатов нет{}", COLOR_YELLOW, COLOR_RESET);
                }
            }
        } else if trimmed.starts_with(":n ") || trimmed.starts_with(":next ") {
            let arg = if trimmed.starts_with(":next ") {
                trimmed[6..].trim()
            } else {
                trimmed[3..].trim()
            };
            match &mut search_session {
                Some(session) => session.show_next(Some(arg)),
                None => {
                    println!("{}больше результатов нет{}", COLOR_YELLOW, COLOR_RESET);
                }
            }
        } else if trimmed.starts_with(":s ") {
            let spec = trimmed[3..].trim();
            if spec.eq_ignore_ascii_case("all") {
                default_batch = None;
                println!("{}Размер порции по умолчанию: {}ВСЕ (без пагинации){}", COLOR_BOLD, COLOR_GREEN, COLOR_RESET);
            } else if let Ok(n) = spec.parse::<usize>() {
                if n > 0 {
                    default_batch = Some(n);
                    println!("{}Размер порции по умолчанию установлен: {}{}{}", COLOR_BOLD, COLOR_GREEN, n, COLOR_RESET);
                } else {
                    println!("{}Размер порции должен быть больше 0{}", COLOR_YELLOW, COLOR_RESET);
                }
            } else {
                println!("{}Использование: :s <число> или :s all{}", COLOR_YELLOW, COLOR_RESET);
            }
        } else if trimmed.starts_with(":p") || trimmed.starts_with(":view") || trimmed.starts_with(":print") {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() > 1 && parts[1].eq_ignore_ascii_case("all") {
                doc.view_content(0);
            } else if parts.len() > 1 {
                if let Ok(n) = parts[1].parse::<usize>() {
                    doc.view_content(n);
                } else {
                    doc.view_content(30);
                }
            } else {
                doc.view_content(30);
            }
        } else if trimmed.starts_with(":o ") || trimmed.starts_with(":open ") {
            let path_to_open = trimmed
                .trim_start_matches(":o ")
                .trim_start_matches(":open ")
                .trim();
            match TextDocument::load_from_file(path_to_open) {
                Ok(new_doc) => {
                    doc = new_doc;
                    search_session = None;
                    println!("{}Файл успешно открыт!{}", COLOR_GREEN, COLOR_RESET);
                    doc.print_info();
                }
                Err(err) => {
                    println!("{}Ошибка: {}{}", COLOR_RED, err, COLOR_RESET);
                }
            }
        } else {
            let (query, limit) = parse_query_and_limit(trimmed, default_batch);
            search_session = start_search(&doc, &query, case_sensitive, limit);
        }
    }
}

fn main() {
    enable_ansi_support();

    let args: Vec<String> = env::args().collect();

    // Проверка аргументов --help / -h / --version / -v
    for arg in args.iter().skip(1) {
        if arg == "-h" || arg == "--help" || arg == "help" {
            print_cli_help();
            return;
        }
        if arg == "-v" || arg == "--version" {
            println!("tut-search v{}", VERSION);
            return;
        }
    }

    print_banner();

    let (file_path, initial_query) = if args.len() >= 2 {
        let query = if args.len() >= 3 {
            Some(args[2..].join(" "))
        } else {
            None
        };
        (args[1].clone(), query)
    } else {
        println!("{}{}Использование:{} tutSearch <путь_к_файлу.txt> [поисковый_запрос]\n", COLOR_BOLD, COLOR_CYAN, COLOR_RESET);
        println!("Для подробной справки запустите: {}tutSearch --help{}\n", COLOR_YELLOW, COLOR_RESET);
        print!("Введите путь к .txt файлу: ");
        let _ = io::stdout().flush();

        let mut user_input = String::new();
        if io::stdin().read_line(&mut user_input).is_err() || user_input.trim().is_empty() {
            println!("{}Путь не указан. Завершение работы.{}", COLOR_RED, COLOR_RESET);
            return;
        }
        (user_input.trim().to_string(), None)
    };

    let doc = match TextDocument::load_from_file(&file_path) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("{}❌ Ошибка при открытии файла: {}{}", COLOR_RED, err, COLOR_RESET);
            std::process::exit(1);
        }
    };

    doc.print_info();

    let case_sensitive = false;
    let mut initial_session = None;

    // Если поисковый запрос был передан в аргументах командной строки
    if let Some(query_str) = initial_query {
        let (query, limit) = parse_query_and_limit(&query_str, Some(DEFAULT_BATCH_SIZE));
        println!(
            "{}Выполняем поиск по переданному аргументу: \"{}\"...{}",
            COLOR_BOLD, query, COLOR_RESET
        );
        initial_session = start_search(&doc, &query, case_sensitive, limit);
    }

    // Запуск интерактивного режима
    interactive_loop(doc, case_sensitive, initial_session);
}
