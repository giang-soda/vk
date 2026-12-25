//! The guarantee list: filters, sorting, paging and totals.

use super::guarantee::{read_deleted_row, read_row, COLUMNS, DEFAULT_ORDER, DELETED_COLUMNS};
use super::reminder::attach_reminders;
use super::{category, err_str, AppResult, Guarantee};
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ColumnFilter {
    pub text: String,
    pub from: String,
    pub to: String,
    /// Ids of the ticked category values, 0 for guarantees without a value. None means no filter.
    pub selected: Option<Vec<i64>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ListQuery {
    /// "active", "expired" or "deleted".
    pub tab: String,
    /// Sort column; empty for the tab's default order.
    pub sort: String,
    pub desc: bool,
    pub filters: BTreeMap<String, ColumnFilter>,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct GuaranteePage {
    pub rows: Vec<Guarantee>,
    /// Actual page, which can be lower than requested when there is less data.
    pub page: i64,
    pub total: i64,
    /// Totals of every guarantee matching the tab and filters, not just this page.
    pub total_amount: f64,
    pub total_deposit: f64,
    pub active: i64,
    pub expired: i64,
    pub deleted: i64,
}

impl ListQuery {
    fn table(&self) -> &'static str {
        if self.tab == "deleted" { "luu_tru" } else { "bao_lanh" }
    }

    /// The next reminder, or the last one if all have passed; same rule as `next_reminder`.
    fn next_reminder_expr(&self, now_text: &str) -> String {
        let source = if self.tab == "deleted" {
            "(SELECT json_extract(value,'$.thoi_diem') AS thoi_diem FROM json_each(b.nhac)) WHERE 1"
        } else {
            "nhac WHERE bao_lanh_id=b.id"
        };
        format!(
            "COALESCE((SELECT MIN(thoi_diem) FROM {source} AND thoi_diem>'{now_text}'),
             (SELECT MAX(thoi_diem) FROM {source}))"
        )
    }

    fn order_by(&self, now_text: &str) -> AppResult<String> {
        let text = |column: &str| format!("NULLIF(bo_dau(b.{column}),'')");
        let expr = match self.sort.as_str() {
            "" if self.tab == "deleted" => return Ok("ORDER BY b.xoa_luc DESC, b.id DESC".into()),
            // Expired tab: most recently expired first.
            "" if self.tab == "expired" => return Ok("ORDER BY b.ngay_het_han DESC, b.id DESC".into()),
            "" => return Ok(DEFAULT_ORDER.into()),
            "contract_no" => text("so_hd"),
            "customer" => text("khach_hang"),
            "project" => text("du_an"),
            "bank" => text("ngan_hang"),
            "guarantee_no" => text("so_thu"),
            "note" => text("ghi_chu"),
            "guarantee_type" => format!("NULLIF(bo_dau({}),'')", category::names_expr(category::GUARANTEE_TYPE)?),
            "issue_date" => "b.ngay_phat_hanh".into(),
            "amount" => "b.gia_tri".into(),
            "deposit_rate" => "b.ty_le_ky_quy".into(),
            "deposit" => DEPOSIT_EXPR.into(),
            "expiry_date" => "b.ngay_het_han".into(),
            "needs_renewal" => "b.can_gia_han".into(),
            "next_reminder" => self.next_reminder_expr(now_text),
            "deleted_at" if self.tab == "deleted" => "b.xoa_luc".into(),
            k => return Err(format!("Cột sắp xếp không hợp lệ: {k}")),
        };
        let direction = if self.desc { "DESC" } else { "ASC" };
        // Blanks always come last.
        Ok(format!("ORDER BY {expr} {direction} NULLS LAST, b.id DESC"))
    }
}

const DEPOSIT_EXPR: &str = "round(b.gia_tri*b.ty_le_ky_quy/100)";

/// WHERE clause and arguments for the tab and the column filters.
fn where_clause(q: &ListQuery, now_text: &str) -> AppResult<(String, Vec<Value>)> {
    let today: Value = now_text[..10].to_string().into();
    let (cond, mut args) = match q.tab.as_str() {
        "active" => ("b.ngay_het_han>=?", vec![today]),
        "expired" => ("b.ngay_het_han<?", vec![today]),
        "deleted" => ("1", vec![]),
        k => return Err(format!("Tab không hợp lệ: {k}")),
    };
    let mut cond = cond.to_string();
    for (k, l) in &q.filters {
        let text = |column: &str, cond: &mut String, args: &mut Vec<Value>| {
            let v = crate::excel::simplify(&l.text);
            if !v.is_empty() {
                cond.push_str(&format!(" AND instr(bo_dau({column}), ?)>0"));
                args.push(v.into());
            }
        };
        let range = |expr: &str, numeric: bool, cond: &mut String, args: &mut Vec<Value>| -> AppResult<()> {
            for (v, op) in [(&l.from, ">="), (&l.to, "<=")] {
                if v.is_empty() {
                    continue;
                }
                cond.push_str(&format!(" AND {expr}{op}?"));
                args.push(if numeric {
                    v.parse::<f64>().map_err(|_| format!("Số lọc không hợp lệ: {v}"))?.into()
                } else {
                    v.clone().into()
                });
            }
            Ok(())
        };
        match k.as_str() {
            "contract_no" => text("b.so_hd", &mut cond, &mut args),
            "customer" => text("b.khach_hang", &mut cond, &mut args),
            "project" => text("b.du_an", &mut cond, &mut args),
            "guarantee_type" => {
                if let Some(ids) = &l.selected {
                    cond.push_str(&format!(" AND {}", category::filter_condition(category::GUARANTEE_TYPE, ids)?));
                }
            }
            "bank" => text("b.ngan_hang", &mut cond, &mut args),
            "guarantee_no" => text("b.so_thu", &mut cond, &mut args),
            "note" => text("b.ghi_chu", &mut cond, &mut args),
            "needs_renewal" => match l.text.as_str() {
                "yes" => cond.push_str(" AND b.can_gia_han=1"),
                "no" => cond.push_str(" AND b.can_gia_han=0"),
                _ => {}
            },
            "issue_date" => range("b.ngay_phat_hanh", false, &mut cond, &mut args)?,
            "expiry_date" => range("b.ngay_het_han", false, &mut cond, &mut args)?,
            "amount" => range("b.gia_tri", true, &mut cond, &mut args)?,
            "deposit_rate" => range("b.ty_le_ky_quy", true, &mut cond, &mut args)?,
            "deposit" => range(DEPOSIT_EXPR, true, &mut cond, &mut args)?,
            "next_reminder" => range(&format!("substr({},1,10)", q.next_reminder_expr(now_text)), false, &mut cond, &mut args)?,
            "deleted_at" if q.tab == "deleted" => range("substr(b.xoa_luc,1,10)", false, &mut cond, &mut args)?,
            _ => return Err(format!("Cột lọc không hợp lệ: {k}")),
        }
    }
    Ok((cond, args))
}

/// Runs `task`, aborting with an error once `is_stale` returns true. For reads only.
pub fn run_cancellable<T>(
    c: &Connection,
    is_stale: impl Fn() -> bool + Send + 'static,
    task: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    if is_stale() {
        return Err("Đã có lần đọc mới hơn".into());
    }
    // Clear it even if `task` panics, or later statements on this connection would be aborted too.
    struct ClearHandler<'a>(&'a Connection);
    impl Drop for ClearHandler<'_> {
        fn drop(&mut self) {
            self.0.progress_handler(0, None::<fn() -> bool>);
        }
    }
    let _clear = ClearHandler(c);
    c.progress_handler(10_000, Some(is_stale));
    task()
}

/// Source table for the condition from `where_clause`. With filters, scan the whole table: following
/// the expiry index jumps to each row separately, over 10 times slower with 1 million guarantees.
fn source(q: &ListQuery, cond: &str) -> String {
    // The tab's own condition has no AND; only filters add one.
    format!("{} b{}", q.table(), if cond.contains(" AND ") { " NOT INDEXED" } else { "" })
}

pub fn list_page(c: &Connection, q: &ListQuery, now_text: &str) -> AppResult<GuaranteePage> {
    let today = &now_text[..10];
    let count_rows = |table: &str, cond: &str, args: Vec<Value>| -> AppResult<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE {cond}"), params_from_iter(args), |r| r.get(0))
            .map_err(err_str)
    };
    let active = count_rows("bao_lanh b", "b.ngay_het_han>=?", vec![today.to_string().into()])?;
    let expired = count_rows("bao_lanh b", "b.ngay_het_han<?", vec![today.to_string().into()])?;
    let deleted = count_rows("luu_tru", "1", vec![])?;
    let (cond, mut args) = where_clause(q, now_text)?;
    let source = source(q, &cond);
    // Every row must be read for the totals, so always scan the table. TOTAL, because SUM fails on integer overflow.
    let (total, total_amount, total_deposit): (i64, f64, f64) = c
        .query_row(
            &format!("SELECT COUNT(*), TOTAL(b.gia_tri), TOTAL({DEPOSIT_EXPR}) FROM {} b NOT INDEXED WHERE {cond}", q.table()),
            params_from_iter(args.clone()),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err_str)?;
    let page_size = q.page_size.clamp(1, 1000);
    let page = q.page.clamp(1, ((total + page_size - 1) / page_size).max(1));
    args.push(page_size.into());
    args.push(((page - 1) * page_size).into());
    let is_deleted = q.tab == "deleted";
    let extra = if is_deleted { DELETED_COLUMNS } else { "" };
    let order_by = q.order_by(now_text)?;
    // Find the ids of the page first, then read all columns, to avoid joining categories for every match.
    let rows = c
        .prepare(&format!(
            "SELECT {COLUMNS}{extra} FROM {} b NOT INDEXED
             WHERE b.id IN (SELECT b.id FROM {source} WHERE {cond} {order_by} LIMIT ? OFFSET ?) {order_by}",
            q.table()
        ))
        .map_err(err_str)?
        .query_map(params_from_iter(args), |r| if is_deleted { read_deleted_row(r, now_text) } else { read_row(r) })
        .map_err(err_str)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err_str)?;
    let rows = if is_deleted { rows } else { attach_reminders(c, rows)? };
    Ok(GuaranteePage { rows, page, total, total_amount, total_deposit, active, expired, deleted })
}

/// Ids of all guarantees matching the tab and filters, for the "select all" button.
pub fn matching_ids(c: &Connection, q: &ListQuery, now_text: &str) -> AppResult<Vec<i64>> {
    let (cond, args) = where_clause(q, now_text)?;
    c.prepare(&format!("SELECT b.id FROM {} WHERE {cond}", source(q, &cond)))
        .map_err(err_str)?
        .query_map(params_from_iter(args), |r| r.get(0))
        .map_err(err_str)?
        .collect::<Result<_, _>>()
        .map_err(err_str)
}
