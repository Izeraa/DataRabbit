// src/datarabbit.rs
// ============================================================================
// 🐇 DataRabbit.rs — Lightweight text database for VulkanFox
// Immutable format: [♜ value ♜]
// Rule #1: UI never stops (errors are logged, never panic)
// Rule #3: Files stay lightweight
// ============================================================================
use std::fmt;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::collections::HashMap;

// ============================================================================
// 1. ERROR HANDLING
// ============================================================================
#[derive(Debug, Clone)]
pub enum DataRabbitError {
    ReadError(String),
    FormatError(String),
    WriteError(String),
}

impl fmt::Display for DataRabbitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataRabbitError::ReadError(msg)   => write!(f, "DataRabbit Read: {}", msg),
            DataRabbitError::FormatError(msg) => write!(f, "DataRabbit Format: {}", msg),
            DataRabbitError::WriteError(msg)  => write!(f, "DataRabbit Write: {}", msg),
        }
    }
}

// ============================================================================
// 2. FORMAT MARKERS (Immutable)
// ============================================================================
const MARKER_OPEN:    &str = "[♜ ";
const MARKER_CLOSE:   &str = " ♜]";
const RMAP_PREFIX:    &str = "rmap+";
const HTML_OPEN:      &str = "<html>";
const HTML_CLOSE:     &str = "</html>";
const MD_OPEN:        &str = "<md>";
const MD_CLOSE:       &str = "</md>";
const IF_PREFIX:      &str = "if(";
const SUBJECT_SEP:    &str = " = ";
const PROP_SEP:       &str = ", ";
const KEY_VAL_SEP:    &str = ":";
const LIST_SEP:       &str = ", ";

// Prefixes for typed lists
const SPELLS_PREFIX:  &str = "Spells:";
const FRIENDS_PREFIX: &str = "Friends:";
const EVENTS_PREFIX:  &str = "Events:";

// ============================================================================
// 3. CELL TYPE ENUM
// ============================================================================
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellType {
    Plain,
    Html,
    Markdown,
    Conditional,
    Subject,
    ListBag,
    SpellsList,
    FriendsList,
    EventsList,
}

// ============================================================================
// 4. LIST TYPE ENUM (for typed lists)
// ============================================================================
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListType {
    Spells,
    Friends,
    Events,
}

// ============================================================================
// 5. DATA STRUCTURES
// ============================================================================
#[derive(Debug, Clone)]
pub struct DialogLine {
    pub condition: String,
    pub text: String,
    pub action: String,
}

#[derive(Debug, Clone)]
pub struct Subject {
    pub name: String,
    pub properties: HashMap<String, String>,
    pub extra_columns: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ListBag {
    pub name: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TypedList {
    pub list_type: ListType,
    pub name: String,
    pub items: Vec<String>,
}

// ============================================================================
// 6. MAIN STRUCTURE (The Grid)
// ============================================================================
pub struct DataRabbit {
    grid: Vec<Vec<String>>,
    path: Option<PathBuf>,
}

impl DataRabbit {
    // ========================================================================
    // CONSTRUCTOR
    // ========================================================================
    pub fn new() -> Self {
        DataRabbit { grid: Vec::new(), path: None }
    }

    // ========================================================================
    // BASIC READ OPERATIONS
    // ========================================================================
    pub fn get(&self, row: usize, col: usize) -> Option<&str> {
        self.grid.get(row)?.get(col).map(|s| s.as_str())
    }

    pub fn get_type(&self, row: usize, col: usize) -> Option<CellType> {
        let cell = self.grid.get(row)?.get(col)?;
        Some(Self::detect_type(cell))
    }

    pub fn get_text(&self, row: usize, col: usize) -> Option<String> {
        let cell = self.grid.get(row)?.get(col)?;
        Some(Self::strip_type_tags(cell))
    }

    /// Returns HTML content (converts Markdown to HTML if needed)
    pub fn get_html(&self, row: usize, col: usize) -> Option<String> {
        let cell = self.grid.get(row)?.get(col)?;
        let cell_type = Self::detect_type(cell);
        let content = Self::strip_type_tags(cell);
        match cell_type {
            CellType::Html        => Some(content),
            CellType::Markdown    => Some(Self::markdown_to_html(&content)),
            CellType::Plain       => Some(Self::escape_html(&content).replace('\n', "<br>")),
            _                     => Some(content),
        }
    }

    pub fn len(&self) -> usize  { self.grid.len() }
    pub fn rows(&self) -> usize { self.grid.len() }
    pub fn cols(&self) -> usize { self.grid.first().map_or(0, |row| row.len()) }

    // ========================================================================
    // BASIC WRITE OPERATIONS
    // ========================================================================
    pub fn set(&mut self, row: usize, col: usize, value: &str) -> Result<(), DataRabbitError> {
        Self::ensure_grid_size(&mut self.grid, row, col);
        self.grid[row][col] = value.to_string();
        Ok(())
    }

    pub fn set_html(&mut self, row: usize, col: usize, html: &str) -> Result<(), DataRabbitError> {
        Self::ensure_grid_size(&mut self.grid, row, col);
        self.grid[row][col] = format!("{}{}{}", HTML_OPEN, html, HTML_CLOSE);
        Ok(())
    }

    pub fn set_markdown(&mut self, row: usize, col: usize, markdown: &str) -> Result<(), DataRabbitError> {
        Self::ensure_grid_size(&mut self.grid, row, col);
        self.grid[row][col] = format!("{}{}{}", MD_OPEN, markdown, MD_CLOSE);
        Ok(())
    }

    pub fn push_row(&mut self, values: Vec<String>) {
        self.grid.push(values);
    }

    // ========================================================================
    // 2D MATRIX CONVERSION (array[row][col])
    // ========================================================================
    pub fn to_2d(&self) -> Vec<Vec<String>> { self.grid.clone() }

    pub fn from_2d(matrix: Vec<Vec<String>>) -> Self {
        DataRabbit { grid: matrix, path: None }
    }

    pub fn as_2d(&self) -> &[Vec<String>] { &self.grid }

    // ========================================================================
    // FILE REFERENCES (rmap+ prefix) — stores PATH only, not content
    // ========================================================================
    pub fn set_file_ref(&mut self, label: &str, path: &Path) {
        let key = format!("{}{}", RMAP_PREFIX, label);
        self.grid.retain(|row| row.first().map_or(true, |c| c != &key));
        self.grid.push(vec![key, path.to_string_lossy().to_string()]);
    }

    pub fn get_file_ref(&self, label: &str) -> Option<&str> {
        let key = format!("{}{}", RMAP_PREFIX, label);
        self.grid.iter()
            .find(|row| row.first().map_or(false, |c| c == &key))
            .and_then(|row| row.get(1))
            .map(|s| s.as_str())
    }

    pub fn list_file_refs(&self) -> Vec<(&str, &str)> {
        self.grid.iter()
            .filter_map(|row| {
                let key = row.first()?;
                if key.starts_with(RMAP_PREFIX) {
                    let label = &key[RMAP_PREFIX.len()..];
                    let path = row.get(1)?;
                    Some((label, path.as_str()))
                } else { None }
            })
            .collect()
    }

    pub fn remove_file_ref(&mut self, label: &str) -> bool {
        let key = format!("{}{}", RMAP_PREFIX, label);
        let before = self.grid.len();
        self.grid.retain(|row| row.first().map_or(true, |c| c != &key));
        self.grid.len() < before
    }

    // ========================================================================
    // CONDITIONAL DIALOG (for games)
    // Format: [♜ if(condition) ♜] [♜ text ♜] [♜ action ♜]
    // ========================================================================
    pub fn set_conditional(&mut self, row: usize, condition: &str, text: &str, action: &str) -> Result<(), DataRabbitError> {
        Self::ensure_grid_size(&mut self.grid, row, 2);
        self.grid[row][0] = format!("{}{}{}", IF_PREFIX, condition, ")");
        self.grid[row][1] = text.to_string();
        self.grid[row][2] = action.to_string();
        Ok(())
    }

    pub fn get_dialog(&self, row: usize) -> Option<DialogLine> {
        let cells = self.grid.get(row)?;
        if cells.len() < 3 { return None; }
        let condition_cell = &cells[0];
        if !condition_cell.starts_with(IF_PREFIX) { return None; }
        let condition = condition_cell[IF_PREFIX.len()..condition_cell.len() - 1].to_string();
        let text = cells[1].clone();
        let action = cells[2].clone();
        Some(DialogLine { condition, text, action })
    }

    pub fn list_dialogs(&self) -> Vec<(usize, DialogLine)> {
        self.grid.iter().enumerate()
            .filter_map(|(row, cells)| {
                if cells.len() >= 3 && cells[0].starts_with(IF_PREFIX) {
                    let condition = cells[0][IF_PREFIX.len()..cells[0].len() - 1].to_string();
                    let text = cells[1].clone();
                    let action = cells[2].clone();
                    Some((row, DialogLine { condition, text, action }))
                } else { None }
            })
            .collect()
    }

    // ========================================================================
    // SUBJECT (entity with properties)
    // Format: [♜ Name = key1:val1, key2:val2 ♜] [extra1] [extra2] ...
    // ========================================================================
    pub fn set_subject(&mut self, row: usize, name: &str, properties: HashMap<String, String>, extra: Vec<String>) -> Result<(), DataRabbitError> {
        let mut props_str = String::new();
        for (i, (key, val)) in properties.iter().enumerate() {
            if i > 0 { props_str.push_str(PROP_SEP); }
            props_str.push_str(&format!("{}{}{}", key, KEY_VAL_SEP, val));
        }
        let subject_cell = format!("{}{}{}", name, SUBJECT_SEP, props_str);
        Self::ensure_grid_size(&mut self.grid, row, 0);
        self.grid[row][0] = subject_cell;
        for (i, extra_val) in extra.iter().enumerate() {
            Self::ensure_grid_size(&mut self.grid, row, i + 1);
            self.grid[row][i + 1] = extra_val.clone();
        }
        Ok(())
    }

    pub fn get_subject(&self, row: usize) -> Option<Subject> {
        let cells = self.grid.get(row)?;
        if cells.is_empty() { return None; }
        let first_cell = &cells[0];
        if !first_cell.contains(SUBJECT_SEP) { return None; }
        if first_cell.starts_with(IF_PREFIX) { return None; }
        if first_cell.starts_with(SPELLS_PREFIX) || first_cell.starts_with(FRIENDS_PREFIX) || first_cell.starts_with(EVENTS_PREFIX) {
            return None;
        }
        let parts: Vec<&str> = first_cell.splitn(2, SUBJECT_SEP).collect();
        if parts.len() != 2 { return None; }
        let name = parts[0].to_string();
        let props_str = parts[1];
        let mut properties = HashMap::new();
        if !props_str.is_empty() {
            for prop in props_str.split(PROP_SEP) {
                if let Some((key, val)) = prop.split_once(KEY_VAL_SEP) {
                    properties.insert(key.trim().to_string(), val.trim().to_string());
                }
            }
        }
        if properties.is_empty() && !props_str.trim().is_empty() { return None; }
        let extra_columns: Vec<String> = cells[1..].to_vec();
        Some(Subject { name, properties, extra_columns })
    }

    pub fn list_subjects(&self) -> Vec<(usize, Subject)> {
        self.grid.iter().enumerate()
            .filter_map(|(row, _)| self.get_subject(row).map(|s| (row, s)))
            .collect()
    }

    // ========================================================================
    // GENERIC LIST BAG (inventory / item bags)
    // Format: [♜ BagName = item1, item2, item3 ♜]
    // ========================================================================
    pub fn set_list_bag(&mut self, row: usize, name: &str, items: Vec<String>) -> Result<(), DataRabbitError> {
        let items_str = items.join(LIST_SEP);
        let bag_cell = format!("{}{}{}", name, SUBJECT_SEP, items_str);
        Self::ensure_grid_size(&mut self.grid, row, 0);
        self.grid[row][0] = bag_cell;
        Ok(())
    }

    pub fn get_list_bag(&self, row: usize) -> Option<ListBag> {
        let cells = self.grid.get(row)?;
        if cells.is_empty() { return None; }
        let first_cell = &cells[0];
        if !first_cell.contains(SUBJECT_SEP) { return None; }
        if first_cell.starts_with(SPELLS_PREFIX) || first_cell.starts_with(FRIENDS_PREFIX) || first_cell.starts_with(EVENTS_PREFIX) {
            return None;
        }
        let parts: Vec<&str> = first_cell.splitn(2, SUBJECT_SEP).collect();
        if parts.len() != 2 { return None; }
        let name = parts[0].to_string();
        let items_str = parts[1];
        let items: Vec<String> = if items_str.trim().is_empty() {
            Vec::new()
        } else {
            items_str.split(LIST_SEP).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
        };
        // If has key:value, it's a Subject, not a ListBag
        if items.iter().any(|item| item.contains(KEY_VAL_SEP)) { return None; }
        Some(ListBag { name, items })
    }

    pub fn list_bags(&self) -> Vec<(usize, ListBag)> {
        self.grid.iter().enumerate()
            .filter_map(|(row, _)| self.get_list_bag(row).map(|b| (row, b)))
            .collect()
    }

    pub fn add_to_bag(&mut self, row: usize, item: &str) -> Result<(), DataRabbitError> {
        if let Some(mut bag) = self.get_list_bag(row) {
            bag.items.push(item.to_string());
            self.set_list_bag(row, &bag.name, bag.items)
        } else {
            Err(DataRabbitError::FormatError("Row is not a valid ListBag".into()))
        }
    }

    pub fn remove_from_bag(&mut self, row: usize, item: &str) -> Result<bool, DataRabbitError> {
        if let Some(mut bag) = self.get_list_bag(row) {
            let before = bag.items.len();
            bag.items.retain(|i| i != item);
            let removed = bag.items.len() < before;
            self.set_list_bag(row, &bag.name, bag.items)?;
            Ok(removed)
        } else {
            Err(DataRabbitError::FormatError("Row is not a valid ListBag".into()))
        }
    }

    pub fn bag_count(&self, row: usize) -> usize {
        self.get_list_bag(row).map_or(0, |b| b.items.len())
    }

    pub fn bag_contains(&self, row: usize, item: &str) -> bool {
        self.get_list_bag(row).map_or(false, |b| b.items.iter().any(|i| i == item))
    }

    // ========================================================================
    // TYPED LISTS (Spells, Friends, Events)
    // Generic helper functions
    // ========================================================================
    fn set_typed_list(&mut self, row: usize, prefix: &str, name: &str, items: Vec<String>) -> Result<(), DataRabbitError> {
        let items_str = items.join(LIST_SEP);
        let cell = format!("{}{}{}{}", prefix, name, SUBJECT_SEP, items_str);
        Self::ensure_grid_size(&mut self.grid, row, 0);
        self.grid[row][0] = cell;
        Ok(())
    }

    fn get_typed_list(&self, row: usize, prefix: &str) -> Option<TypedList> {
        let cells = self.grid.get(row)?;
        if cells.is_empty() { return None; }
        let first_cell = &cells[0];
        if !first_cell.starts_with(prefix) { return None; }
        let after_prefix = &first_cell[prefix.len()..];
        let parts: Vec<&str> = after_prefix.splitn(2, SUBJECT_SEP).collect();
        if parts.len() != 2 { return None; }
        let name = parts[0].trim().to_string();
        let items_str = parts[1];
        let items: Vec<String> = if items_str.trim().is_empty() {
            Vec::new()
        } else {
            items_str.split(LIST_SEP).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
        };
        let list_type = match prefix {
            SPELLS_PREFIX  => ListType::Spells,
            FRIENDS_PREFIX => ListType::Friends,
            EVENTS_PREFIX  => ListType::Events,
            _              => return None,
        };
        Some(TypedList { list_type, name, items })
    }

    // ------------------------------------------------------------------------
    // SPELLS (Magic spells)
    // ------------------------------------------------------------------------
    pub fn set_spells(&mut self, row: usize, name: &str, spells: Vec<String>) -> Result<(), DataRabbitError> {
        self.set_typed_list(row, SPELLS_PREFIX, name, spells)
    }

    pub fn get_spells(&self, row: usize) -> Option<TypedList> {
        let list = self.get_typed_list(row, SPELLS_PREFIX)?;
        if list.list_type != ListType::Spells { return None; }
        Some(list)
    }

    pub fn add_spell(&mut self, row: usize, spell: &str) -> Result<(), DataRabbitError> {
        if let Some(mut list) = self.get_spells(row) {
            list.items.push(spell.to_string());
            self.set_spells(row, &list.name, list.items)
        } else {
            Err(DataRabbitError::FormatError("Row is not a Spells list".into()))
        }
    }

    pub fn remove_spell(&mut self, row: usize, spell: &str) -> Result<bool, DataRabbitError> {
        if let Some(mut list) = self.get_spells(row) {
            let before = list.items.len();
            list.items.retain(|s| s != spell);
            let removed = list.items.len() < before;
            self.set_spells(row, &list.name, list.items)?;
            Ok(removed)
        } else {
            Err(DataRabbitError::FormatError("Row is not a Spells list".into()))
        }
    }

    pub fn has_spell(&self, row: usize, spell: &str) -> bool {
        self.get_spells(row).map_or(false, |l| l.items.iter().any(|s| s == spell))
    }

    pub fn spell_count(&self, row: usize) -> usize {
        self.get_spells(row).map_or(0, |l| l.items.len())
    }

    // ------------------------------------------------------------------------
    // FRIENDS
    // ------------------------------------------------------------------------
    pub fn set_friends(&mut self, row: usize, name: &str, friends: Vec<String>) -> Result<(), DataRabbitError> {
        self.set_typed_list(row, FRIENDS_PREFIX, name, friends)
    }

    pub fn get_friends(&self, row: usize) -> Option<TypedList> {
        let list = self.get_typed_list(row, FRIENDS_PREFIX)?;
        if list.list_type != ListType::Friends { return None; }
        Some(list)
    }

    pub fn add_friend(&mut self, row: usize, friend: &str) -> Result<(), DataRabbitError> {
        if let Some(mut list) = self.get_friends(row) {
            list.items.push(friend.to_string());
            self.set_friends(row, &list.name, list.items)
        } else {
            Err(DataRabbitError::FormatError("Row is not a Friends list".into()))
        }
    }

    pub fn remove_friend(&mut self, row: usize, friend: &str) -> Result<bool, DataRabbitError> {
        if let Some(mut list) = self.get_friends(row) {
            let before = list.items.len();
            list.items.retain(|f| f != friend);
            let removed = list.items.len() < before;
            self.set_friends(row, &list.name, list.items)?;
            Ok(removed)
        } else {
            Err(DataRabbitError::FormatError("Row is not a Friends list".into()))
        }
    }

    pub fn has_friend(&self, row: usize, friend: &str) -> bool {
        self.get_friends(row).map_or(false, |l| l.items.iter().any(|f| f == friend))
    }

    pub fn friend_count(&self, row: usize) -> usize {
        self.get_friends(row).map_or(0, |l| l.items.len())
    }

    // ------------------------------------------------------------------------
    // EVENTS
    // ------------------------------------------------------------------------
    pub fn set_events(&mut self, row: usize, name: &str, events: Vec<String>) -> Result<(), DataRabbitError> {
        self.set_typed_list(row, EVENTS_PREFIX, name, events)
    }

    pub fn get_events(&self, row: usize) -> Option<TypedList> {
        let list = self.get_typed_list(row, EVENTS_PREFIX)?;
        if list.list_type != ListType::Events { return None; }
        Some(list)
    }

    pub fn add_event(&mut self, row: usize, event: &str) -> Result<(), DataRabbitError> {
        if let Some(mut list) = self.get_events(row) {
            list.items.push(event.to_string());
            self.set_events(row, &list.name, list.items)
        } else {
            Err(DataRabbitError::FormatError("Row is not an Events list".into()))
        }
    }

    pub fn remove_event(&mut self, row: usize, event: &str) -> Result<bool, DataRabbitError> {
        if let Some(mut list) = self.get_events(row) {
            let before = list.items.len();
            list.items.retain(|e| e != event);
            let removed = list.items.len() < before;
            self.set_events(row, &list.name, list.items)?;
            Ok(removed)
        } else {
            Err(DataRabbitError::FormatError("Row is not an Events list".into()))
        }
    }

    pub fn has_event(&self, row: usize, event: &str) -> bool {
        self.get_events(row).map_or(false, |l| l.items.iter().any(|e| e == event))
    }

    pub fn event_count(&self, row: usize) -> usize {
        self.get_events(row).map_or(0, |l| l.items.len())
    }

    // ------------------------------------------------------------------------
    // LIST ALL TYPED LISTS
    // ------------------------------------------------------------------------
    pub fn list_all_typed(&self) -> Vec<(usize, TypedList)> {
        self.grid.iter().enumerate()
            .filter_map(|(row, _)| {
                if let Some(list) = self.get_spells(row) { return Some((row, list)); }
                if let Some(list) = self.get_friends(row) { return Some((row, list)); }
                if let Some(list) = self.get_events(row) { return Some((row, list)); }
                None
            })
            .collect()
    }

    pub fn list_by_type(&self, list_type: ListType) -> Vec<(usize, TypedList)> {
        self.list_all_typed()
            .into_iter()
            .filter(|(_, list)| list.list_type == list_type)
            .collect()
    }

    // ========================================================================
    // PERSISTENCE (LOAD/SAVE)
    // ========================================================================
    pub fn load(path: &Path) -> Result<Self, DataRabbitError> {
        let file = fs::File::open(path)
            .map_err(|e| DataRabbitError::ReadError(format!("Cannot open '{}': {}", path.display(), e)))?;
        let reader = BufReader::new(file);
        let mut grid = Vec::new();
        for line_result in reader.lines() {
            let line_text = line_result.map_err(|e| DataRabbitError::ReadError(e.to_string()))?;
            if line_text.trim().is_empty() {
                grid.push(vec![String::new()]);
                continue;
            }
            let cells = Self::parse_line(&line_text)?;
            grid.push(cells);
        }
        Ok(Self { grid, path: Some(path.to_path_buf()) })
    }

    pub fn save(&self, path: &Path) -> Result<(), DataRabbitError> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
        }
        let mut file = fs::File::create(path)
            .map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
        for row in &self.grid {
            for (index, cell) in row.iter().enumerate() {
                write!(file, "{}{}{}", MARKER_OPEN, Self::escape(cell), MARKER_CLOSE)
                    .map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
                if index < row.len() - 1 {
                    write!(file, " ").unwrap();
                }
            }
            writeln!(file).map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
        }
        Ok(())
    }

    pub fn save_here(&self) -> Result<(), DataRabbitError> {
        match &self.path {
            Some(path) => self.save(path),
            None => Err(DataRabbitError::WriteError("No source path defined".into())),
        }
    }

    // ========================================================================
    // EXPORT TO CSV
    // ========================================================================
    pub fn to_csv(&self, path: &Path) -> Result<(), DataRabbitError> {
        let mut file = fs::File::create(path)
            .map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
        for row in &self.grid {
            for (i, cell) in row.iter().enumerate() {
                let content = Self::strip_type_tags(cell);
                let needs_quotes = content.contains(',') || content.contains('\n') || content.contains('"');
                if needs_quotes {
                    let escaped = content.replace('"', "\"\"");
                    write!(file, "\"{}\"", escaped)
                        .map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
                } else {
                    write!(file, "{}", content)
                        .map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
                }
                if i < row.len() - 1 { write!(file, ",").unwrap(); }
            }
            writeln!(file).map_err(|e| DataRabbitError::WriteError(e.to_string()))?;
        }
        Ok(())
    }

    // ========================================================================
    // CELL TYPE DETECTION (Private)
    // ========================================================================
    fn detect_type(cell: &str) -> CellType {
        if cell.starts_with(IF_PREFIX) && cell.ends_with(')') {
            return CellType::Conditional;
        }
        if cell.starts_with(SPELLS_PREFIX) { return CellType::SpellsList; }
        if cell.starts_with(FRIENDS_PREFIX) { return CellType::FriendsList; }
        if cell.starts_with(EVENTS_PREFIX) { return CellType::EventsList; }
        if cell.starts_with(HTML_OPEN) && cell.ends_with(HTML_CLOSE) {
            return CellType::Html;
        }
        if cell.starts_with(MD_OPEN) && cell.ends_with(MD_CLOSE) {
            return CellType::Markdown;
        }
        if cell.contains(SUBJECT_SEP) {
            let parts: Vec<&str> = cell.splitn(2, SUBJECT_SEP).collect();
            if parts.len() == 2 {
                let has_keyval = parts[1].split(PROP_SEP).any(|p| p.contains(KEY_VAL_SEP));
                if has_keyval { return CellType::Subject; }
                if !parts[1].trim().is_empty() { return CellType::ListBag; }
                return CellType::Subject;
            }
        }
        CellType::Plain
    }

    fn strip_type_tags(cell: &str) -> String {
        if cell.starts_with(HTML_OPEN) && cell.ends_with(HTML_CLOSE) {
            cell[HTML_OPEN.len()..cell.len() - HTML_CLOSE.len()].to_string()
        } else if cell.starts_with(MD_OPEN) && cell.ends_with(MD_CLOSE) {
            cell[MD_OPEN.len()..cell.len() - MD_CLOSE.len()].to_string()
        } else if cell.starts_with(IF_PREFIX) && cell.ends_with(')') {
            cell[IF_PREFIX.len()..cell.len() - 1].to_string()
        } else {
            cell.to_string()
        }
    }

    // ========================================================================
    // MARKDOWN → HTML CONVERTER
    // Supports: h1-h6, p, strong, em, u, del, mark, code, pre,
    //           sub, sup, br, hr
    // Shortcut: \\ becomes <br>
    // ========================================================================
    pub fn markdown_to_html(markdown: &str) -> String {
        let mut html = String::new();
        let mut in_paragraph = false;
        let mut in_code_block = false;
        for line in markdown.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") {
                if in_code_block {
                    html.push_str("</code></pre>\n");
                    in_code_block = false;
                } else {
                    if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; }
                    html.push_str("<pre><code>");
                    in_code_block = true;
                }
                continue;
            }
            if in_code_block {
                html.push_str(&Self::escape_html(line));
                html.push('\n');
                continue;
            }
            if trimmed.is_empty() {
                if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; }
                continue;
            }
            if trimmed == "---" || trimmed == "***" || trimmed == "___" {
                if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; }
                html.push_str("<hr>\n");
                continue;
            }
            if let Some(c) = trimmed.strip_prefix("###### ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h6>{}</h6>\n", Self::process_inline_markdown(c))); continue; }
            else if let Some(c) = trimmed.strip_prefix("##### ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h5>{}</h5>\n", Self::process_inline_markdown(c))); continue; }
            else if let Some(c) = trimmed.strip_prefix("#### ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h4>{}</h4>\n", Self::process_inline_markdown(c))); continue; }
            else if let Some(c) = trimmed.strip_prefix("### ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h3>{}</h3>\n", Self::process_inline_markdown(c))); continue; }
            else if let Some(c) = trimmed.strip_prefix("## ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h2>{}</h2>\n", Self::process_inline_markdown(c))); continue; }
            else if let Some(c) = trimmed.strip_prefix("# ") { if in_paragraph { html.push_str("</p>\n"); in_paragraph = false; } html.push_str(&format!("<h1>{}</h1>\n", Self::process_inline_markdown(c))); continue; }
            if !in_paragraph {
                html.push_str("<p>");
                in_paragraph = true;
            } else {
                if line.ends_with("  ") { html.push_str("<br>"); } else { html.push(' '); }
            }
            let clean = if line.ends_with("  ") { line.trim_end() } else { line };
            html.push_str(&Self::process_inline_markdown(clean.trim()));
        }
        if in_paragraph { html.push_str("</p>\n"); }
        if in_code_block { html.push_str("</code></pre>\n"); }
        html
    }

    fn process_inline_markdown(text: &str) -> String {
        let mut result = text.to_string();
        // \\ = <br> shortcut
        result = result.replace("\\\\", "<br>");
        // Inline code: `text`
        while let Some(start) = result.find('`') {
            if let Some(end) = result[start + 1..].find('`') {
                let end = start + 1 + end;
                let content = Self::escape_html(&result[start + 1..end]);
                result = format!("{}<code>{}</code>{}", &result[..start], content, &result[end + 1..]);
            } else { break; }
        }
        // Bold: **text**
        while let Some(start) = result.find("**") {
            if let Some(end) = result[start + 2..].find("**") {
                let end = start + 2 + end;
                let content = &result[start + 2..end];
                result = format!("{}<strong>{}</strong>{}", &result[..start], content, &result[end + 2..]);
            } else { break; }
        }
        // Italic: *text*
        while let Some(start) = result.find('*') {
            if let Some(end) = result[start + 1..].find('*') {
                let end = start + 1 + end;
                let content = &result[start + 1..end];
                result = format!("{}<em>{}</em>{}", &result[..start], content, &result[end + 1..]);
            } else { break; }
        }
        // Underline: __text__
        while let Some(start) = result.find("__") {
            if let Some(end) = result[start + 2..].find("__") {
                let end = start + 2 + end;
                let content = &result[start + 2..end];
                result = format!("{}<u>{}</u>{}", &result[..start], content, &result[end + 2..]);
            } else { break; }
        }
        // Strikethrough: ~~text~~
        while let Some(start) = result.find("~~") {
            if let Some(end) = result[start + 2..].find("~~") {
                let end = start + 2 + end;
                let content = &result[start + 2..end];
                result = format!("{}<del>{}</del>{}", &result[..start], content, &result[end + 2..]);
            } else { break; }
        }
        // Highlight: ==text==
        while let Some(start) = result.find("==") {
            if let Some(end) = result[start + 2..].find("==") {
                let end = start + 2 + end;
                let content = &result[start + 2..end];
                result = format!("{}<mark>{}</mark>{}", &result[..start], content, &result[end + 2..]);
            } else { break; }
        }
        // Superscript: ^text^
        while let Some(start) = result.find('^') {
            if let Some(end) = result[start + 1..].find('^') {
                let end = start + 1 + end;
                let content = &result[start + 1..end];
                result = format!("{}<sup>{}</sup>{}", &result[..start], content, &result[end + 1..]);
            } else { break; }
        }
        // Subscript: ~text~
        while let Some(start) = result.find('~') {
            if let Some(end) = result[start + 1..].find('~') {
                let end = start + 1 + end;
                let content = &result[start + 1..end];
                result = format!("{}<sub>{}</sub>{}", &result[..start], content, &result[end + 1..]);
            } else { break; }
        }
        result
    }

    fn escape_html(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }

    fn ensure_grid_size(grid: &mut Vec<Vec<String>>, row: usize, col: usize) {
        while grid.len() <= row { grid.push(Vec::new()); }
        let current_row = &mut grid[row];
        while current_row.len() <= col { current_row.push(String::new()); }
    }

    // ========================================================================
    // PARSER AND FORMATTER (Private)
    // ========================================================================
    fn parse_line(line: &str) -> Result<Vec<String>, DataRabbitError> {
        let mut cells = Vec::new();
        let mut rest = line;
        while !rest.is_empty() {
            rest = rest.trim_start();
            if rest.is_empty() { break; }
            if !rest.starts_with('[') {
                return Err(DataRabbitError::FormatError("Expected '['".into()));
            }
            rest = &rest[1..];
            if !rest.starts_with(MARKER_OPEN.trim_start_matches('[')) {
                return Err(DataRabbitError::FormatError("Missing ♜ marker".into()));
            }
            let start_val = MARKER_OPEN.len() - 1;
            if rest.len() < start_val {
                return Err(DataRabbitError::FormatError("Line too short".into()));
            }
            rest = &rest[start_val..];
            let end = rest.find(MARKER_CLOSE)
                .ok_or_else(|| DataRabbitError::FormatError("Missing ' ♜]'".into()))?;
            let raw_value = &rest[..end];
            rest = &rest[end + MARKER_CLOSE.len()..];
            cells.push(Self::unescape(raw_value)?);
        }
        if cells.is_empty() { cells.push(String::new()); }
        Ok(cells)
    }

    fn unescape(text: &str) -> Result<String, DataRabbitError> {
        let mut result = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n')  => result.push('\n'),
                    Some('r')  => result.push('\r'),
                    Some('t')  => result.push('\t'),
                    Some('\\') => result.push('\\'),
                    Some('[')  => result.push('['),
                    Some(']')  => result.push(']'),
                    Some('x')  => {
                        let hi = chars.next().unwrap_or('0');
                        let lo = chars.next().unwrap_or('0');
                        let hi_val = hi.to_digit(16).unwrap_or(0) as u8;
                        let lo_val = lo.to_digit(16).unwrap_or(0) as u8;
                        let byte = (hi_val << 4) | lo_val;
                        if byte != 0 { result.push(byte as char); }
                    }
                    _ => result.push('\\'),
                }
            } else {
                result.push(c);
            }
        }
        Ok(result)
    }

    fn escape(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    }
}

// ============================================================================
// 7. TESTS
// ============================================================================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_grid() {
        let mut db = DataRabbit::new();
        db.set(0, 0, "Ana").unwrap();
        db.set(0, 1, "30").unwrap();
        assert_eq!(db.get(0, 0), Some("Ana"));
        assert_eq!(db.get(0, 1), Some("30"));
        assert_eq!(db.rows(), 1);
        assert_eq!(db.cols(), 2);
    }

    #[test]
    fn test_matrix_2d() {
        let matrix = vec![
            vec!["id".into(), "name".into()],
            vec!["1".into(), "maria".into()],
        ];
        let db = DataRabbit::from_2d(matrix);
        assert_eq!(db.rows(), 2);
        assert_eq!(db.cols(), 2);
        assert_eq!(db.get(1, 1), Some("maria"));
        let copy = db.to_2d();
        assert_eq!(copy[1][1], "maria");
    }

    #[test]
    fn test_cell_types() {
        let mut db = DataRabbit::new();
        db.set(0, 0, "plain").unwrap();
        db.set_html(0, 1, "<b>bold</b>").unwrap();
        db.set_markdown(0, 2, "**bold**").unwrap();
        assert_eq!(db.get_type(0, 0), Some(CellType::Plain));
        assert_eq!(db.get_type(0, 1), Some(CellType::Html));
        assert_eq!(db.get_type(0, 2), Some(CellType::Markdown));
    }

    #[test]
    fn test_markdown_to_html() {
        let md = "# Title\n**bold** *italic* __underline__ ~~del~~ ==mark== `code` ^sup^ ~sub~";
        let html = DataRabbit::markdown_to_html(md);
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<em>italic</em>"));
        assert!(html.contains("<u>underline</u>"));
        assert!(html.contains("<del>del</del>"));
        assert!(html.contains("<mark>mark</mark>"));
        assert!(html.contains("<code>code</code>"));
        assert!(html.contains("<sup>sup</sup>"));
        assert!(html.contains("<sub>sub</sub>"));
    }

    #[test]
    fn test_br_shortcut() {
        let md = "Linha 1\\\\Linha 2";
        let html = DataRabbit::markdown_to_html(md);
        assert!(html.contains("<br>"), "HTML should contain <br>: {}", html);
    }

    #[test]
    fn test_file_refs() {
        let mut db = DataRabbit::new();
        db.set_file_ref("doc", Path::new("/home/a.pdf"));
        assert_eq!(db.get_file_ref("doc"), Some("/home/a.pdf"));
        assert!(db.remove_file_ref("doc"));
        assert_eq!(db.get_file_ref("doc"), None);
    }

    #[test]
    fn test_conditional_dialog() {
        let mut db = DataRabbit::new();
        db.set_conditional(0, "player.has_sword", "Hello!", "give").unwrap();
        let dialog = db.get_dialog(0).unwrap();
        assert_eq!(dialog.condition, "player.has_sword");
        assert_eq!(dialog.text, "Hello!");
        assert_eq!(dialog.action, "give");
    }

    #[test]
    fn test_subject() {
        let mut db = DataRabbit::new();
        let mut props = HashMap::new();
        props.insert("health".into(), "100".into());
        props.insert("mana".into(), "50".into());
        db.set_subject(0, "Player", props, vec!["sword".into()]).unwrap();
        let subject = db.get_subject(0).unwrap();
        assert_eq!(subject.name, "Player");
        assert_eq!(subject.properties.get("health"), Some(&"100".to_string()));
        assert_eq!(subject.extra_columns, vec!["sword"]);
    }

    #[test]
    fn test_list_bag() {
        let mut db = DataRabbit::new();
        db.set_list_bag(0, "Inventory", vec!["sword".into(), "shield".into()]).unwrap();
        let bag = db.get_list_bag(0).unwrap();
        assert_eq!(bag.name, "Inventory");
        assert_eq!(bag.items.len(), 2);
        db.add_to_bag(0, "potion").unwrap();
        assert_eq!(db.bag_count(0), 3);
        assert!(db.bag_contains(0, "potion"));
        db.remove_from_bag(0, "shield").unwrap();
        assert!(!db.bag_contains(0, "shield"));
    }

    #[test]
    fn test_spells_list() {
        let mut db = DataRabbit::new();
        db.set_spells(0, "Mage", vec!["fireball".into(), "heal".into()]).unwrap();
        let list = db.get_spells(0).unwrap();
        assert_eq!(list.name, "Mage");
        assert_eq!(list.list_type, ListType::Spells);
        assert!(db.has_spell(0, "fireball"));
        db.add_spell(0, "ice").unwrap();
        assert_eq!(db.spell_count(0), 3);
        db.remove_spell(0, "heal").unwrap();
        assert!(!db.has_spell(0, "heal"));
    }

    #[test]
    fn test_friends_list() {
        let mut db = DataRabbit::new();
        db.set_friends(0, "Guild", vec!["Ana".into(), "Bob".into()]).unwrap();
        assert!(db.has_friend(0, "Ana"));
        db.add_friend(0, "Carol").unwrap();
        assert_eq!(db.friend_count(0), 3);
        db.remove_friend(0, "Bob").unwrap();
        assert!(!db.has_friend(0, "Bob"));
    }

    #[test]
    fn test_events_list() {
        let mut db = DataRabbit::new();
        db.set_events(0, "Quest1", vec!["start".into(), "boss".into()]).unwrap();
        assert!(db.has_event(0, "boss"));
        db.add_event(0, "reward").unwrap();
        assert_eq!(db.event_count(0), 3);
        db.remove_event(0, "start").unwrap();
        assert!(!db.has_event(0, "start"));
    }

    #[test]
    fn test_type_distinction() {
        let mut db = DataRabbit::new();
        db.set_spells(0, "Magic", vec!["fire".into()]).unwrap();
        db.set_friends(1, "Guild", vec!["Ana".into()]).unwrap();
        db.set_events(2, "Quest", vec!["start".into()]).unwrap();
        assert_eq!(db.get_type(0, 0), Some(CellType::SpellsList));
        assert_eq!(db.get_type(1, 0), Some(CellType::FriendsList));
        assert_eq!(db.get_type(2, 0), Some(CellType::EventsList));
        assert!(db.get_spells(1).is_none());
        assert!(db.get_friends(0).is_none());
    }

    #[test]
    fn test_parse_and_format() {
        let line = "[♜ Ana ♜] [♜ 30 ♜]";
        let cells = DataRabbit::parse_line(line).unwrap();
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0], "Ana");
        assert_eq!(cells[1], "30");
    }

    #[test]
    fn test_escapes() {
        let original = "Linha1\nLinha2\t[x]";
        let escaped = DataRabbit::escape(original);
        let unescaped = DataRabbit::unescape(&escaped).unwrap();
        assert_eq!(original, unescaped);
    }
}