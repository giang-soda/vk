//! Categories: guarantee fields that only accept values from a list managed by the user.
//!
//! Table `thu_gia_tri` links guarantee ids to value ids. It is shared by all categories and by both
//! active and deleted guarantees (the two tables share one id sequence). To add a category: add an
//! entry to `FIELDS`, a `CategoryInput` in the form and a column in the list; no schema change needed.

use crate::db::{err_str, Guarantee, AppResult};
use crate::excel::simplify;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

struct FieldDef {
    key: &'static str,
    name: &'static str,
    defaults: &'static [&'static str],
}

pub const GUARANTEE_TYPE: &str = "loai_bao_lanh";

const FIELDS: &[FieldDef] = &[FieldDef {
    key: GUARANTEE_TYPE,
    name: "Loại bảo lãnh",
    defaults: &["BL tạm ứng", "BL thực hiện hợp đồng", "BL bảo hành"],
}];

const MAX_NAME_CHARS: usize = 100;

/// A value selected on a guarantee. Id 0 is a new value from an Excel file, not in the category yet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SelectedValue {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryValue {
    pub id: i64,
    pub name: String,
    /// Number of active and deleted guarantees using the value; only counted on request.
    pub in_use: i64,
    pub deleted: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Category {
    pub key: &'static str,
    pub name: &'static str,
    pub multiple: bool,
    pub values: Vec<CategoryValue>,
}

fn find_field(key: &str) -> AppResult<&'static FieldDef> {
    FIELDS.iter().find(|t| t.key == key).ok_or_else(|| format!("Danh mục không hợp lệ: {key}"))
}

fn normalize(s: &str) -> String {
    s.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Splits "A; B" into values, dropping blanks and repeats.
fn split_values(s: &str) -> Vec<String> {
    let mut list: Vec<String> = vec![];
    for v in s.split([';', '\n']).map(normalize) {
        if !v.is_empty() && !list.iter().any(|x| same_name(x, &v)) {
            list.push(v);
        }
    }
    list
}

fn validate_name(name: &str) -> AppResult<String> {
    let t = normalize(name);
    if t.is_empty() {
        return Err("Chưa nhập tên giá trị".into());
    }
    if t.contains(';') {
        return Err("Tên giá trị không được chứa dấu chấm phẩy".into());
    }
    if t.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Tên giá trị dài quá {MAX_NAME_CHARS} ký tự"));
    }
    Ok(t)
}

/// Creates the category tables and converts the old text column to ids. Runs once, inside the
/// transaction of `db::migrate`.
pub fn migrate_v1(c: &Connection) -> AppResult<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS danh_muc (khoa TEXT PRIMARY KEY, nhieu INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS danh_muc_gia_tri (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            khoa TEXT NOT NULL REFERENCES danh_muc(khoa),
            ten TEXT NOT NULL,
            UNIQUE (khoa, ten));
         -- thu_id is an id in either bao_lanh or luu_tru, so it cannot be a foreign key;
         -- the two triggers below remove links once a guarantee is in neither table.
         CREATE TABLE thu_gia_tri (
            thu_id INTEGER NOT NULL,
            gia_tri_id INTEGER NOT NULL REFERENCES danh_muc_gia_tri(id),
            PRIMARY KEY (thu_id, gia_tri_id)) WITHOUT ROWID;
         CREATE INDEX thu_gia_tri_nguoc ON thu_gia_tri(gia_tri_id, thu_id);",
    )
    .map_err(err_str)?;
    let key = GUARANTEE_TYPE;
    let t = find_field(key)?;
    // If the file already has categories, do not add back defaults the user has deleted.
    if c.execute("INSERT OR IGNORE INTO danh_muc (khoa) VALUES (?1)", [key]).map_err(err_str)? > 0 {
        for v in t.defaults {
            insert_value(c, key, &normalize(v))?;
        }
    }
    let mut list = load(c, t)?.values;
    let mut multiple = false;
    for table in ["bao_lanh", "luu_tru"] {
        let texts: Vec<String> = c
            .prepare(&format!("SELECT DISTINCT loai_bao_lanh FROM {table} WHERE loai_bao_lanh<>''"))
            .map_err(err_str)?
            .query_map([], |r| r.get(0))
            .map_err(err_str)?
            .collect::<Result<_, _>>()
            .map_err(err_str)?;
        for old in texts {
            let values = split_values(&old);
            multiple |= values.len() > 1;
            for v in values {
                let id = match list.iter().find(|g| same_name(&g.name, &v)) {
                    Some(g) => g.id,
                    None => {
                        let id = insert_value(c, key, &v)?;
                        list.push(CategoryValue { id, name: v, in_use: 0, deleted: 0 });
                        id
                    }
                };
                c.execute(
                    &format!("INSERT OR IGNORE INTO thu_gia_tri SELECT id, ?1 FROM {table} WHERE loai_bao_lanh=?2"),
                    params![id, old],
                )
                .map_err(err_str)?;
            }
        }
        c.execute_batch(&format!("ALTER TABLE {table} DROP COLUMN loai_bao_lanh;")).map_err(err_str)?;
    }
    if multiple {
        c.execute("UPDATE danh_muc SET nhieu=1 WHERE khoa=?1", [key]).map_err(err_str)?;
    }
    c.execute_batch(
        "CREATE TRIGGER bao_lanh_don_gia_tri AFTER DELETE ON bao_lanh
         WHEN NOT EXISTS (SELECT 1 FROM luu_tru WHERE id=OLD.id)
         BEGIN DELETE FROM thu_gia_tri WHERE thu_id=OLD.id; END;
         CREATE TRIGGER luu_tru_don_gia_tri AFTER DELETE ON luu_tru
         WHEN NOT EXISTS (SELECT 1 FROM bao_lanh WHERE id=OLD.id)
         BEGIN DELETE FROM thu_gia_tri WHERE thu_id=OLD.id; END;",
    )
    .map_err(err_str)
}

/// Categories newly declared in `FIELDS` by a release are created with their default values.
pub fn seed_new_categories(c: &Connection) -> AppResult<()> {
    for t in FIELDS {
        if c.execute("INSERT OR IGNORE INTO danh_muc (khoa) VALUES (?1)", [t.key]).map_err(err_str)? > 0 {
            for v in t.defaults {
                insert_value(c, t.key, &normalize(v))?;
            }
        }
    }
    Ok(())
}

fn insert_value(c: &Connection, key: &str, name: &str) -> AppResult<i64> {
    c.execute("INSERT INTO danh_muc_gia_tri (khoa, ten) VALUES (?1,?2)", [key, name]).map_err(err_str)?;
    Ok(c.last_insert_rowid())
}

/// SQL column returning the selected values of guarantee `b` as JSON; read it with `parse_selected`.
pub const SELECTED_COLUMN: &str = "(SELECT json_group_array(json_array(g.khoa, g.id, g.ten))
    FROM thu_gia_tri t JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE t.thu_id=b.id)";

pub type GuaranteeCategories = std::collections::BTreeMap<String, Vec<SelectedValue>>;

pub fn parse_selected(json: &str) -> GuaranteeCategories {
    let mut list: Vec<(String, i64, String)> = serde_json::from_str(json).unwrap_or_default();
    // Same order as in the category.
    list.sort_by_key(|x| x.1);
    let mut result = GuaranteeCategories::new();
    for (key, id, name) in list {
        result.entry(key).or_default().push(SelectedValue { id, name });
    }
    result
}

/// Names of the selected values joined with "; ", for display and export.
pub fn selected_names(b: &Guarantee, key: &str) -> String {
    let list = b.categories.get(key).map(|v| v.as_slice()).unwrap_or_default();
    list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join("; ")
}

/// SQL expression for the value names of guarantee `b`, used for sorting.
pub fn names_expr(key: &str) -> AppResult<String> {
    Ok(format!(
        "(SELECT group_concat(g.ten, '; ' ORDER BY g.id) FROM thu_gia_tri t
          JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE t.thu_id=b.id AND g.khoa='{}')",
        find_field(key)?.key
    ))
}

/// SQL condition: guarantee `b` has at least one value in `ids`; id 0 means no value selected.
pub fn filter_condition(key: &str, ids: &[i64]) -> AppResult<String> {
    let key = find_field(key)?.key;
    let id_list: Vec<String> = ids.iter().map(|x| x.to_string()).collect();
    let has_value = format!("b.id IN (SELECT thu_id FROM thu_gia_tri WHERE gia_tri_id IN ({}))", id_list.join(","));
    Ok(if ids.contains(&0) {
        format!(
            "({has_value} OR b.id NOT IN (SELECT t.thu_id FROM thu_gia_tri t
              JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE g.khoa='{key}'))"
        )
    } else {
        has_value
    })
}

fn load(c: &Connection, t: &FieldDef) -> AppResult<Category> {
    let multiple = c
        .prepare_cached("SELECT nhieu FROM danh_muc WHERE khoa=?1")
        .and_then(|mut s| s.query_row([t.key], |r| r.get(0)))
        .map_err(err_str)?;
    let values = c
        .prepare_cached("SELECT id, ten FROM danh_muc_gia_tri WHERE khoa=?1 ORDER BY id")
        .and_then(|mut s| {
            s.query_map([t.key], |r| Ok(CategoryValue { id: r.get(0)?, name: r.get(1)?, in_use: 0, deleted: 0 }))?.collect()
        })
        .map_err(err_str)?;
    Ok(Category { key: t.key, name: t.name, multiple, values })
}

pub fn all_categories(c: &Connection, with_counts: bool) -> AppResult<Vec<Category>> {
    let mut list = FIELDS.iter().map(|t| load(c, t)).collect::<AppResult<Vec<_>>>()?;
    if !with_counts {
        return Ok(list);
    }
    let count_by_value = |table: &str| -> AppResult<HashMap<i64, i64>> {
        c.prepare(&format!(
            "SELECT gia_tri_id, COUNT(*) FROM thu_gia_tri WHERE thu_id IN (SELECT id FROM {table}) GROUP BY 1"
        ))
        .map_err(err_str)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err_str)?
        .collect::<Result<_, _>>()
        .map_err(err_str)
    };
    let (active_counts, deleted_counts) = (count_by_value("bao_lanh")?, count_by_value("luu_tru")?);
    for g in list.iter_mut().flat_map(|d| &mut d.values) {
        g.in_use = active_counts.get(&g.id).copied().unwrap_or(0);
        g.deleted = deleted_counts.get(&g.id).copied().unwrap_or(0);
    }
    Ok(list)
}

fn ensure_unique(d: &Category, name: &str, except_id: i64) -> AppResult<()> {
    match d.values.iter().find(|g| g.id != except_id && same_name(&g.name, name)) {
        Some(g) => Err(format!("Đã có giá trị \"{}\"", g.name)),
        None => Ok(()),
    }
}

pub fn add(c: &Connection, key: &str, name: &str) -> AppResult<i64> {
    let d = load(c, find_field(key)?)?;
    let name = validate_name(name)?;
    ensure_unique(&d, &name, 0)?;
    insert_value(c, key, &name)
}

fn find_value(c: &Connection, id: i64) -> AppResult<(&'static FieldDef, String)> {
    let (key, name): (String, String) = c
        .query_row("SELECT khoa, ten FROM danh_muc_gia_tri WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(err_str)?
        .ok_or("Giá trị này không còn trong danh mục")?;
    Ok((find_field(&key)?, name))
}

/// Guarantees only store ids, so renaming here changes the name everywhere it is used.
pub fn rename(c: &Connection, id: i64, name: &str) -> AppResult<()> {
    let (t, _) = find_value(c, id)?;
    let name = validate_name(name)?;
    ensure_unique(&load(c, t)?, &name, id)?;
    c.execute("UPDATE danh_muc_gia_tri SET ten=?2 WHERE id=?1", params![id, name]).map(|_| ()).map_err(err_str)
}

/// Fails if any guarantee id matches the query, naming at most 2 of them (contract no. - guarantee no.).
fn ensure_unused(c: &Connection, guarantee_ids: &str, reason: &str) -> AppResult<()> {
    let count_in = |table: &str| -> AppResult<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE id IN ({guarantee_ids})"), [], |r| r.get(0)).map_err(err_str)
    };
    let (active_count, deleted_count) = (count_in("bao_lanh")?, count_in("luu_tru")?);
    if active_count + deleted_count == 0 {
        return Ok(());
    }
    let mut examples: Vec<String> = c
        .prepare(&format!(
            "SELECT so_hd, so_thu, 0 FROM bao_lanh WHERE id IN ({guarantee_ids})
             UNION ALL SELECT so_hd, so_thu, 1 FROM luu_tru WHERE id IN ({guarantee_ids}) LIMIT 2"
        ))
        .map_err(err_str)?
        .query_map([], |r| {
            let (contract, number, deleted): (String, String, bool) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let contract = if contract.is_empty() { "chưa có số HĐ" } else { &contract };
            let number = if number.is_empty() { "chưa có số thư" } else { &number };
            Ok(format!("({contract} - {number}{})", if deleted { ", ở trang Đã xóa" } else { "" }))
        })
        .map_err(err_str)?
        .collect::<Result<_, _>>()
        .map_err(err_str)?;
    if active_count + deleted_count > 2 {
        examples.push("...".into());
    }
    let hint = if deleted_count > 0 {
        " Thư ở trang Đã xóa cần khôi phục để sửa, hoặc xóa vĩnh viễn."
    } else {
        ""
    };
    Err(format!("{reason} {} thư bảo lãnh: {}.{hint}", active_count + deleted_count, examples.join(", ")).replace("....", "..."))
}

pub fn remove(c: &Connection, id: i64) -> AppResult<()> {
    let (_, name) = find_value(c, id)?;
    ensure_unused(
        c,
        &format!("SELECT thu_id FROM thu_gia_tri WHERE gia_tri_id={id}"),
        &format!("Không xóa được. \"{name}\" đang được dùng trong"),
    )?;
    c.execute("DELETE FROM danh_muc_gia_tri WHERE id=?1", [id]).map(|_| ()).map_err(err_str)
}

pub fn set_multiple(c: &Connection, key: &str, multiple: bool) -> AppResult<()> {
    let key = find_field(key)?.key;
    if !multiple {
        ensure_unused(
            c,
            &format!(
                "SELECT t.thu_id FROM thu_gia_tri t JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id
                 WHERE g.khoa='{key}' GROUP BY t.thu_id HAVING COUNT(*)>1"
            ),
            "Chưa chuyển sang chọn một được. Đang có nhiều giá trị trong",
        )?;
    }
    c.execute("UPDATE danh_muc SET nhieu=?2 WHERE khoa=?1", params![key, multiple]).map(|_| ()).map_err(err_str)
}

/// Stores the selected values of a guarantee. Values must exist in the category and respect its
/// single or multiple mode; the name is only used for new values from Excel (id 0).
pub fn save(c: &Connection, guarantee_id: i64, b: &Guarantee) -> AppResult<()> {
    let mut ids: Vec<i64> = vec![];
    for t in FIELDS {
        let Some(selected) = b.categories.get(t.key).filter(|v| !v.is_empty()) else { continue };
        let d = load(c, t)?;
        let mut field_ids: Vec<i64> = vec![];
        for x in selected {
            let g = d.values.iter().find(|g| if x.id == 0 { same_name(&g.name, &x.name) } else { g.id == x.id });
            let g = g.ok_or_else(|| format!("{} \"{}\" không còn trong trang Danh mục", t.name, x.name))?;
            if !field_ids.contains(&g.id) {
                field_ids.push(g.id);
            }
        }
        ensure_single(&d, &field_ids.iter().filter_map(|i| d.values.iter().find(|g| g.id == *i)).map(|g| g.name.clone()).collect::<Vec<_>>())?;
        ids.extend(field_ids);
    }
    c.prepare_cached("DELETE FROM thu_gia_tri WHERE thu_id=?1").and_then(|mut s| s.execute([guarantee_id])).map_err(err_str)?;
    for id in ids {
        c.prepare_cached("INSERT INTO thu_gia_tri (thu_id, gia_tri_id) VALUES (?1,?2)")
            .and_then(|mut s| s.execute([guarantee_id, id]))
            .map_err(err_str)?;
    }
    Ok(())
}

fn ensure_single(d: &Category, list: &[String]) -> AppResult<()> {
    if list.len() > 1 && !d.multiple {
        return Err(format!("{} chỉ được chọn một giá trị, đang có: {}", d.name, list.join("; ")));
    }
    Ok(())
}

/// Matches an Excel cell against the category, ignoring case and accents. Unknown values get id 0
/// so that `new_values` can report them to the user.
pub fn match_excel(catalog: &[Category], key: &str, cell: &str, b: &mut Guarantee) -> AppResult<()> {
    let Some(d) = catalog.iter().find(|d| d.key == key) else { return Ok(()) };
    let list = split_values(cell);
    ensure_single(d, &list)?;
    let mut selected: Vec<SelectedValue> = vec![];
    for v in list {
        let found = d
            .values
            .iter()
            .find(|g| same_name(&g.name, &v))
            .or_else(|| d.values.iter().find(|g| simplify(&g.name) == simplify(&v)));
        let x = match found {
            Some(g) => SelectedValue { id: g.id, name: g.name.clone() },
            None => SelectedValue { id: 0, name: validate_name(&v).map_err(|e| format!("{}: {e}", d.name))? },
        };
        if !selected.contains(&x) {
            selected.push(x);
        }
    }
    if !selected.is_empty() {
        b.categories.insert(key.into(), selected);
    }
    Ok(())
}

/// Values in the guarantees to import that the category does not have yet: (category, value).
pub fn new_values(list: &[Guarantee]) -> Vec<(String, String)> {
    let mut pending: Vec<(String, String)> = vec![];
    for (key, selected) in list.iter().flat_map(|b| &b.categories) {
        for x in selected.iter().filter(|x| x.id == 0) {
            if !pending.iter().any(|(k, t)| k == key && same_name(t, &x.name)) {
                pending.push((key.clone(), x.name.clone()));
            }
        }
    }
    pending
}

/// Adds new values from an Excel file to the category, once the user has agreed to import.
pub fn add_from_excel(c: &Connection, list: &[Guarantee]) -> AppResult<()> {
    for (key, name) in new_values(list) {
        let d = load(c, find_field(&key)?)?;
        if !d.values.iter().any(|g| same_name(&g.name, &name)) {
            add(c, &key, &name)?;
        }
    }
    Ok(())
}

pub fn category_name(key: &str) -> &'static str {
    find_field(key).map_or("", |t| t.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    const K: &str = GUARANTEE_TYPE;

    fn test_db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::init_schema(&c).unwrap();
        c
    }
    fn selected(list: &[(i64, &str)]) -> GuaranteeCategories {
        [(K.to_string(), list.iter().map(|(id, t)| SelectedValue { id: *id, name: t.to_string() }).collect())].into()
    }
    fn sample(contract: &str) -> Guarantee {
        Guarantee { contract_no: contract.into(), guarantee_no: format!("T-{contract}"), expiry_date: "2027-01-20".into(), ..Default::default() }
    }
    /// Saves a guarantee with the given values, by name.
    fn save_with(c: &mut Connection, id: i64, contract: &str, types: &[&str]) -> AppResult<i64> {
        let list: Vec<(i64, &str)> = types.iter().map(|t| (id_of(c, t), *t)).collect();
        db::save(c, &Guarantee { id, categories: selected(&list), ..sample(contract) }, "2027-01-01T08:00")
    }
    fn names(c: &Connection) -> Vec<String> {
        all_categories(c, false).unwrap()[0].values.iter().map(|g| g.name.clone()).collect()
    }
    /// Unknown values return an id that does not exist.
    fn id_of(c: &Connection, t: &str) -> i64 {
        all_categories(c, false).unwrap()[0].values.iter().find(|g| g.name == t).map_or(999, |g| g.id)
    }
    fn types(c: &Connection) -> Vec<String> {
        let mut list: Vec<_> = db::all_guarantees(c).unwrap().iter().map(|b| format!("{}:{}", b.contract_no, selected_names(b, K))).collect();
        list.sort();
        list
    }
    fn link_count(c: &Connection) -> i64 {
        c.query_row("SELECT COUNT(*) FROM thu_gia_tri", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn defaults_do_not_come_back() {
        let c = test_db();
        assert_eq!(names(&c), ["BL tạm ứng", "BL thực hiện hợp đồng", "BL bảo hành"]);
        assert!(!all_categories(&c, false).unwrap()[0].multiple);
        remove(&c, id_of(&c, "BL bảo hành")).unwrap();
        db::init_schema(&c).unwrap();
        assert_eq!(names(&c), ["BL tạm ứng", "BL thực hiện hợp đồng"]);
    }

    /// A file from an old release, with the guarantee type still stored as text.
    fn legacy_db(extra_sql: &str) -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::create_base_tables(&c).unwrap();
        for (table, id, types) in [
            ("bao_lanh", 1, "bl TẠM ứng"),
            ("bao_lanh", 2, "BL dự thầu"),
            ("bao_lanh", 3, ""),
            ("luu_tru", 4, "BL khác"),
            ("luu_tru", 5, "BL dự thầu"),
        ] {
            let (extra_columns, extra_values) = if table == "luu_tru" { (", xoa_luc, nhac", ",'2027-01-01T08:00','[]'") } else { ("", "") };
            c.execute_batch(&format!(
                "INSERT INTO {table} (id, so_hd, khach_hang, du_an, loai_bao_lanh, ngan_hang, so_thu, gia_tri,
                    ty_le_ky_quy, ngay_het_han, can_gia_han, ghi_chu, emails{extra_columns})
                 VALUES ({id},'{id}','','','{types}','','T{id}',5,0,'2027-01-20',0,'','[]'{extra_values});"
            ))
            .unwrap();
        }
        c.execute_batch(extra_sql).unwrap();
        c
    }

    #[test]
    fn migrates_book_without_categories() {
        let mut c = legacy_db("");
        db::init_schema(&c).unwrap();
        assert_eq!(names(&c)[3..], ["BL dự thầu", "BL khác"]);
        assert_eq!(types(&c), ["1:BL tạm ứng", "2:BL dự thầu", "3:"]);
        assert_eq!(link_count(&c), 4);
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
        // Reopening does not run it again; restored guarantees still have their types.
        db::init_schema(&c).unwrap();
        db::restore(&mut c, &[4, 5], "2027-01-02T08:00").unwrap();
        assert_eq!(types(&c)[3..], ["4:BL khác", "5:BL dự thầu"]);
    }

    #[test]
    fn migrates_book_with_multiple_category() {
        let c = legacy_db(
            "CREATE TABLE danh_muc (khoa TEXT PRIMARY KEY, nhieu INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE danh_muc_gia_tri (id INTEGER PRIMARY KEY AUTOINCREMENT,
                khoa TEXT NOT NULL REFERENCES danh_muc(khoa), ten TEXT NOT NULL, UNIQUE (khoa, ten));
             INSERT INTO danh_muc VALUES ('loai_bao_lanh', 1);
             INSERT INTO danh_muc_gia_tri (id, khoa, ten) VALUES (7,'loai_bao_lanh','BL dự thầu'),(9,'loai_bao_lanh','BL khác');
             UPDATE bao_lanh SET loai_bao_lanh='BL khác; BL dự thầu' WHERE id=3;
             UPDATE bao_lanh SET loai_bao_lanh='' WHERE id=1;",
        );
        db::init_schema(&c).unwrap();
        // Keeps the old ids and does not add back deleted defaults.
        assert_eq!((names(&c), id_of(&c, "BL khác")), (vec!["BL dự thầu".to_string(), "BL khác".into()], 9));
        assert!(all_categories(&c, false).unwrap()[0].multiple);
        assert_eq!(types(&c), ["1:", "2:BL dự thầu", "3:BL dự thầu; BL khác"]);
    }

    #[test]
    fn failed_migration_rolls_back_and_newer_file_is_rejected() {
        // A trigger with the same name makes the last step fail, after the old column was dropped.
        let c = legacy_db("CREATE TRIGGER luu_tru_don_gia_tri AFTER DELETE ON luu_tru BEGIN SELECT 1; END;");
        assert!(db::init_schema(&c).is_err());
        let v: String = c.query_row("SELECT loai_bao_lanh FROM bao_lanh WHERE id=2", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "BL dự thầu");
        c.execute_batch("DROP TRIGGER luu_tru_don_gia_tri").unwrap();
        db::init_schema(&c).unwrap();
        assert_eq!(types(&c)[1], "2:BL dự thầu");
        c.execute_batch("PRAGMA user_version=99").unwrap();
        assert!(db::init_schema(&c).unwrap_err().contains("mới hơn"));
    }

    #[test]
    fn opening_old_file_backs_up_once() {
        let dir = std::env::temp_dir().join(format!("tbl_upgrade_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("du-lieu.db");
        legacy_db("").execute("VACUUM INTO ?1", [f.to_string_lossy()]).unwrap();
        let file_count = || std::fs::read_dir(&dir).unwrap().count();
        drop(db::open_db(&f).unwrap());
        assert_eq!(file_count(), 2);
        drop(db::open_db(&f).unwrap());
        assert_eq!(file_count(), 2);
        let backup = std::fs::read_dir(&dir).unwrap().map(|x| x.unwrap().path()).find(|p| *p != f).unwrap();
        let n: i64 = Connection::open(backup)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM bao_lanh WHERE loai_bao_lanh='BL dự thầu'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removal_is_blocked_even_by_deleted_guarantees() {
        let mut c = test_db();
        let v = id_of(&c, "BL bảo hành");
        let a = save_with(&mut c, 0, "HD1", &["BL bảo hành"]).unwrap();
        let e = remove(&c, v).unwrap_err();
        assert!(e.contains("1 thư bảo lãnh: (HD1 - T-HD1).") && !e.contains("..."), "{e}");
        db::archive(&mut c, &[a], "2027-01-02T08:00").unwrap();
        assert!(remove(&c, v).unwrap_err().contains("(HD1 - T-HD1, ở trang Đã xóa)"));
        let x = save_with(&mut c, 0, "HD2", &["BL bảo hành"]).unwrap();
        let y = save_with(&mut c, 0, "HD3", &["BL bảo hành"]).unwrap();
        let e = remove(&c, v).unwrap_err();
        assert!(e.contains("3 thư bảo lãnh: (HD2 - T-HD2), (HD3 - T-HD3), ... Thư ở"), "{e}");
        // Even without our check, SQLite refuses the deletion.
        assert!(c.execute("DELETE FROM danh_muc_gia_tri WHERE id=?1", [v]).is_err());
        db::archive(&mut c, &[x, y], "2027-01-02T08:00").unwrap();
        db::purge(&mut c, &[a, x]).unwrap();
        assert_eq!(link_count(&c), 1);
        db::clean_archive(&c, "2027-03-02T08:00").unwrap();
        assert_eq!(link_count(&c), 0);
        remove(&c, v).unwrap();
    }

    #[test]
    fn single_and_multiple_modes() {
        let mut c = test_db();
        assert!(save_with(&mut c, 0, "1", &["BL tạm ứng", "BL bảo hành"]).unwrap_err().contains("chỉ được chọn một"));
        assert!(save_with(&mut c, 0, "1", &["Lạ"]).unwrap_err().contains("\"Lạ\" không còn trong trang Danh mục"));
        assert!(db::all_guarantees(&c).unwrap().is_empty());
        set_multiple(&c, K, true).unwrap();
        let a = save_with(&mut c, 0, "1", &["BL bảo hành", "BL tạm ứng", "BL bảo hành"]).unwrap();
        assert_eq!(types(&c), ["1:BL tạm ứng; BL bảo hành"]);
        let x = save_with(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        db::archive(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let d = &all_categories(&c, true).unwrap()[0];
        assert_eq!(d.values.iter().map(|g| (g.in_use, g.deleted)).collect::<Vec<_>>(), [(1, 0), (0, 0), (1, 1)]);
        assert!(set_multiple(&c, K, false).unwrap_err().contains("(1 - T-1)"));
        save_with(&mut c, a, "1", &["BL tạm ứng"]).unwrap();
        set_multiple(&c, K, false).unwrap();
        save_with(&mut c, a, "1", &[]).unwrap();
        assert_eq!(types(&c), ["1:"]);
    }

    #[test]
    fn filter_and_sort() {
        let mut c = test_db();
        set_multiple(&c, K, true).unwrap();
        let (advance, warranty) = (id_of(&c, "BL tạm ứng"), id_of(&c, "BL bảo hành"));
        save_with(&mut c, 0, "1", &["BL tạm ứng", "BL bảo hành"]).unwrap();
        let x = save_with(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        save_with(&mut c, 0, "3", &["BL bảo hành"]).unwrap();
        save_with(&mut c, 0, "4", &[]).unwrap();
        db::archive(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let view = |tab: &str, sort: &str, desc: bool, selected: Option<Vec<i64>>| {
            let filters = [("guarantee_type".to_string(), db::ColumnFilter { selected, ..Default::default() })].into();
            let q = db::ListQuery { tab: tab.into(), filters, page_size: 10, sort: sort.into(), desc, ..Default::default() };
            let r = db::list_page(&c, &q, "2027-01-02T08:00").unwrap();
            assert_eq!(r.total as usize, r.rows.len());
            assert_eq!(db::matching_ids(&c, &q, "2027-01-02T08:00").unwrap().len(), r.rows.len());
            r.rows.into_iter().map(|b| b.contract_no).collect::<Vec<_>>().join("")
        };
        let active = |list: &[i64]| view("active", "contract_no", false, Some(list.to_vec()));
        assert_eq!(view("active", "contract_no", false, None), "134");
        assert_eq!([active(&[]), active(&[0]), active(&[advance]), active(&[warranty]), active(&[warranty, advance]), active(&[advance, 0])], ["", "4", "1", "13", "13", "14"]);
        assert_eq!([view("deleted", "", false, Some(vec![warranty])), view("deleted", "", false, Some(vec![advance, 0]))], ["2", ""]);
        // Blanks always come last.
        assert_eq!([view("active", "guarantee_type", false, None), view("active", "guarantee_type", true, None)], ["314", "134"]);
    }

    #[test]
    fn add_and_rename() {
        let mut c = test_db();
        assert!(add(&c, K, " bl  TẠM ứng ").unwrap_err().contains("Đã có"));
        assert!(add(&c, K, "  ").is_err() && add(&c, K, "a;b").is_err() && add(&c, "so_hd; DROP", "x").is_err());
        save_with(&mut c, 0, "1", &["BL bảo hành"]).unwrap();
        let x = save_with(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        db::archive(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let v = id_of(&c, "BL bảo hành");
        assert!(rename(&c, v, "BL TẠM ỨNG").is_err());
        rename(&c, v, "Bảo hành").unwrap();
        db::restore(&mut c, &[x], "2027-01-03T08:00").unwrap();
        assert_eq!(types(&c), ["1:Bảo hành", "2:Bảo hành"]);
    }

    #[test]
    fn import_from_excel() {
        let mut c = test_db();
        let catalog = all_categories(&c, false).unwrap();
        let mut list = [sample("1"), sample("2"), sample("3"), sample("4")];
        for (b, cell) in list.iter_mut().zip(["bl tam ung", "BL dự thầu", "bl DỰ thầu", ""]) {
            match_excel(&catalog, K, cell, b).unwrap();
        }
        assert_eq!(list[0].categories, selected(&[(1, "BL tạm ứng")]));
        assert!(match_excel(&catalog, K, "A; B", &mut sample("5")).is_err());
        assert_eq!(new_values(&list), [(K.to_string(), "BL dự thầu".to_string())]);
        db::save_many(&mut c, &list, "2027-01-01T08:00").unwrap();
        assert_eq!(types(&c), ["1:BL tạm ứng", "2:BL dự thầu", "3:BL dự thầu", "4:"]);
        assert_eq!(names(&c).len(), 4);
    }
}
