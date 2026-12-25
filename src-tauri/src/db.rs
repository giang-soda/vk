//! Lưu trữ SQLite: bản ghi bảo lãnh, lịch nhắc và cài đặt.

use crate::danh_muc;
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type KetQua<T> = Result<T, String>;

pub fn loi(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub const DINH_DANG_GIO: &str = "%Y-%m-%dT%H:%M";

/// Thời điểm hiện tại theo giờ máy. Chuỗi dạng này so sánh được theo thứ tự từ điển.
pub fn bay_gio() -> String {
    Local::now().format(DINH_DANG_GIO).to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BaoLanh {
    pub id: i64,
    pub so_hd: String,
    pub khach_hang: String,
    pub du_an: String,
    /// Các giá trị đã chọn theo từng danh mục, ví dụ "loai_bao_lanh".
    pub danh_muc: danh_muc::DanhMucCuaThu,
    pub ngan_hang: String,
    pub so_thu: String,
    pub ngay_phat_hanh: Option<String>,
    pub gia_tri: i64,
    /// Đơn vị phần trăm, ví dụ 10.0 là 10%.
    pub ty_le_ky_quy: f64,
    pub ngay_het_han: String,
    pub can_gia_han: bool,
    /// Cột "Ngày nhắc gia hạn": tính từ lịch nhắc khi đọc, không dùng khi lưu.
    pub ngay_nhac_gia_han: Option<String>,
    pub ghi_chu: String,
    pub emails: Vec<String>,
    pub nhac: Vec<Nhac>,
    /// Chỉ có ở bản ghi trong tab Đã xóa.
    pub xoa_luc: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Nhac {
    pub id: i64,
    pub thoi_diem: String,
    pub mail_tt: String,
    pub mail_loi: Option<String>,
    pub dialog_tt: String,
}

/// Một lần nhắc kèm bản ghi của nó.
#[derive(Debug, Clone, Serialize)]
pub struct NhacDenHan {
    pub id: i64,
    pub so_lan_thu: i64,
    pub con_ngay: i64,
    pub bao_lanh: BaoLanh,
}

/// Phiên bản cấu trúc dữ liệu, ghi trong `user_version` của file. Đổi cấu trúc thì tăng số này và
/// thêm một bước vào `nang_cap`; mỗi file chỉ đi qua mỗi bước một lần.
const PHIEN_BAN: i64 = 1;

pub fn mo(duong_dan: &std::path::Path) -> KetQua<Connection> {
    let c = Connection::open(duong_dan).map_err(loi)?;
    let v = phien_ban(&c)?;
    let co_du_lieu: bool =
        c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name='bao_lanh')", [], |r| r.get(0)).map_err(loi)?;
    if v < PHIEN_BAN && co_du_lieu {
        // Không ghi đè bản sao của lần nâng cấp trước.
        let ten = format!("du-lieu-truoc-nang-cap-{}.db", Local::now().format("%Y%m%d-%H%M%S"));
        let sao = duong_dan.with_file_name(ten);
        c.execute("VACUUM INTO ?1", [sao.to_string_lossy()])
            .map_err(|e| format!("Không sao lưu được dữ liệu trước khi nâng cấp: {e}"))?;
    }
    khoi_tao(&c)?;
    Ok(c)
}

fn phien_ban(c: &Connection) -> KetQua<i64> {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(loi)
}

/// Chuẩn bị kết nối và nâng cấp file cũ nếu cần.
pub fn khoi_tao(c: &Connection) -> KetQua<()> {
    c.create_scalar_function(
        "bo_dau",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |x| Ok(crate::excel::rut_gon(&x.get::<Option<String>>(0)?.unwrap_or_default())),
    )
    .map_err(loi)?;
    c.execute_batch("PRAGMA foreign_keys = ON;").map_err(loi)?;
    nang_cap(c)?;
    danh_muc::them_danh_muc_moi(c)
}

/// Cả bước nâng cấp nằm trong một giao dịch: hỏng giữa chừng thì file trở về như cũ.
fn nang_cap(c: &Connection) -> KetQua<()> {
    let v = phien_ban(c)?;
    if v > PHIEN_BAN {
        return Err("Dữ liệu được tạo bởi phiên bản ứng dụng mới hơn. Hãy cài bản mới nhất.".into());
    }
    if v == PHIEN_BAN {
        return Ok(());
    }
    let tx = c.unchecked_transaction().map_err(loi)?;
    if v < 1 {
        tao_bang_goc(&tx)?;
        danh_muc::nang_cap_1(&tx)?;
    }
    tx.pragma_update(None, "user_version", PHIEN_BAN).map_err(loi)?;
    tx.commit().map_err(loi)
}

/// Cấu trúc trước khi có số phiên bản. Giữ nguyên để file mới và file cũ đi cùng một đường.
pub fn tao_bang_goc(c: &Connection) -> KetQua<()> {
    // mail_tt:   cho | da_gui | loi | that_bai | gop | bo_qua
    // dialog_tt: cho | dang_hien | nhac_lai | da_xem | gop | bo_qua
    c.execute_batch(
        "         CREATE TABLE IF NOT EXISTS bao_lanh (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL, ngay_nhac_gia_han TEXT,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS nhac (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            bao_lanh_id INTEGER NOT NULL REFERENCES bao_lanh(id) ON DELETE CASCADE,
            thoi_diem TEXT NOT NULL,
            nguon TEXT NOT NULL,
            mail_tt TEXT NOT NULL DEFAULT 'cho',
            mail_lan_thu INTEGER NOT NULL DEFAULT 0,
            mail_lai_luc TEXT, mail_loi TEXT,
            dialog_tt TEXT NOT NULL DEFAULT 'cho',
            dialog_lai_luc TEXT,
            UNIQUE (bao_lanh_id, thoi_diem));
         CREATE INDEX IF NOT EXISTS bao_lanh_het_han ON bao_lanh(ngay_het_han);
         DROP INDEX IF EXISTS nhac_thoi_diem;
         CREATE INDEX IF NOT EXISTS nhac_mail ON nhac(mail_tt, thoi_diem);
         CREATE INDEX IF NOT EXISTS nhac_dialog ON nhac(dialog_tt, thoi_diem);
         -- Bản ghi đã xóa, tách khỏi bảng chính. nhac là JSON để khôi phục nguyên lịch.
         CREATE TABLE IF NOT EXISTS luu_tru (
            id INTEGER PRIMARY KEY,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL,
            xoa_luc TEXT NOT NULL, nhac TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS luu_tru_xoa_luc ON luu_tru(xoa_luc);
         CREATE TABLE IF NOT EXISTS cai_dat (khoa TEXT PRIMARY KEY, gia_tri TEXT NOT NULL);",
    )
    .map_err(loi)
}

// ---------- Bản ghi ----------

const COT: &str = const_format::concatcp!(
    "b.id, b.so_hd, b.khach_hang, b.du_an, ", danh_muc::COT_DA_CHON, ", b.ngan_hang, b.so_thu,
    b.ngay_phat_hanh, b.gia_tri, b.ty_le_ky_quy, b.ngay_het_han, b.can_gia_han,
    b.ghi_chu, b.emails"
);
const SO_COT: usize = 14;

fn doc_dong(r: &Row) -> rusqlite::Result<BaoLanh> {
    let emails: String = r.get(13)?;
    Ok(BaoLanh {
        id: r.get(0)?,
        so_hd: r.get(1)?,
        khach_hang: r.get(2)?,
        du_an: r.get(3)?,
        danh_muc: danh_muc::doc_da_chon(&r.get::<_, String>(4)?),
        ngan_hang: r.get(5)?,
        so_thu: r.get(6)?,
        ngay_phat_hanh: r.get(7)?,
        gia_tri: r.get(8)?,
        ty_le_ky_quy: r.get(9)?,
        ngay_het_han: r.get(10)?,
        can_gia_han: r.get(11)?,
        ngay_nhac_gia_han: None,
        ghi_chu: r.get(12)?,
        emails: serde_json::from_str(&emails).unwrap_or_default(),
        nhac: vec![],
        xoa_luc: None,
    })
}

/// Đọc thêm sau `COT` với bảng `luu_tru`.
const COT_DA_XOA: &str = ", b.xoa_luc, b.nhac";

fn doc_dong_da_xoa(r: &Row, bay_gio: &str) -> rusqlite::Result<BaoLanh> {
    let mut b = doc_dong(r)?;
    b.xoa_luc = r.get(SO_COT)?;
    b.nhac = serde_json::from_str(&r.get::<_, String>(SO_COT + 1)?).unwrap_or_default();
    b.ngay_nhac_gia_han = ngay_nhac(&b.nhac, bay_gio);
    Ok(b)
}

/// Gắn lịch nhắc và ngày nhắc sắp tới vào từng bản ghi.
fn kem_nhac(c: &Connection, mut ds: Vec<BaoLanh>) -> KetQua<Vec<BaoLanh>> {
    let nay = bay_gio();
    let mut st = c
        .prepare(
            "SELECT id, thoi_diem, mail_tt, mail_loi, dialog_tt
             FROM nhac WHERE bao_lanh_id=?1 ORDER BY thoi_diem",
        )
        .map_err(loi)?;
    for b in &mut ds {
        b.nhac = st
            .query_map([b.id], |r| {
                Ok(Nhac {
                    id: r.get(0)?,
                    thoi_diem: r.get(1)?,
                    mail_tt: r.get(2)?,
                    mail_loi: r.get(3)?,
                    dialog_tt: r.get(4)?,
                })
            })
            .map_err(loi)?
            .collect::<Result<_, _>>()
            .map_err(loi)?;
        b.ngay_nhac_gia_han = ngay_nhac(&b.nhac, &nay);
    }
    Ok(ds)
}

/// Gần hết hạn nhất lên đầu.
const THU_TU: &str = "ORDER BY b.ngay_het_han, b.id DESC";

/// Toàn bộ sổ, dùng cho nhập và xuất Excel. Giao diện dùng `trang_danh_sach`.
pub fn danh_sach(c: &Connection) -> KetQua<Vec<BaoLanh>> {
    // Một giao dịch đọc cho cả sổ, nếu không SQLite khóa và mở khóa file lại ở từng thư.
    let c = &c.unchecked_transaction().map_err(loi)?;
    let ds = c
        .prepare(&format!("SELECT {COT} FROM bao_lanh b {THU_TU}"))
        .map_err(loi)?
        .query_map([], doc_dong)
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    kem_nhac(c, ds)
}

pub fn theo_ids(c: &Connection, ids: &[i64], da_xoa: bool) -> KetQua<Vec<BaoLanh>> {
    let (bang, them) = if da_xoa { ("luu_tru", COT_DA_XOA) } else { ("bao_lanh", "") };
    let nay = bay_gio();
    let mut st = c
        .prepare(&format!("SELECT {COT}{them} FROM {bang} b WHERE b.id=?1"))
        .map_err(loi)?;
    let mut ds = vec![];
    for id in ids {
        let b = st.query_row([id], |r| if da_xoa { doc_dong_da_xoa(r, &nay) } else { doc_dong(r) });
        ds.extend(b.optional().map_err(loi)?);
    }
    if da_xoa { Ok(ds) } else { kem_nhac(c, ds) }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Loc {
    pub chu: String,
    pub tu: String,
    pub den: String,
    /// Id các giá trị danh mục được tick, 0 là thư chưa chọn giá trị nào. Không có thì không lọc.
    pub chon: Option<Vec<i64>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TruyVan {
    /// "con" (còn hạn), "het" (hết hạn) hoặc "xoa" (đã xóa).
    pub tab: String,
    /// Cột sắp xếp; rỗng là mặc định của tab.
    pub sap: String,
    pub giam: bool,
    pub loc: BTreeMap<String, Loc>,
    pub trang: i64,
    pub so_dong: i64,
}

#[derive(Debug, Serialize)]
pub struct TrangDanhSach {
    pub dong: Vec<BaoLanh>,
    /// Trang thực tế, có thể nhỏ hơn trang yêu cầu khi dữ liệu ít đi.
    pub trang: i64,
    pub tong: i64,
    /// Tổng của mọi thư khớp tab và bộ lọc, không chỉ trang này.
    pub tong_gia_tri: f64,
    pub tong_ky_quy: f64,
    pub con: i64,
    pub het: i64,
    pub xoa: i64,
}

impl TruyVan {
    fn bang(&self) -> &'static str {
        if self.tab == "xoa" { "luu_tru" } else { "bao_lanh" }
    }

    /// Ngày nhắc sắp tới, hết thì lấy lần cuối; cùng quy tắc với `ngay_nhac`.
    fn bt_ngay_nhac(&self, bay_gio: &str) -> String {
        let nguon = if self.tab == "xoa" {
            "(SELECT json_extract(value,'$.thoi_diem') AS thoi_diem FROM json_each(b.nhac)) WHERE 1"
        } else {
            "nhac WHERE bao_lanh_id=b.id"
        };
        format!(
            "substr(COALESCE((SELECT MIN(thoi_diem) FROM {nguon} AND thoi_diem>'{bay_gio}'),
             (SELECT MAX(thoi_diem) FROM {nguon})),1,10)"
        )
    }

    fn thu_tu(&self, bay_gio: &str) -> KetQua<String> {
        let chu = |cot: &str| format!("NULLIF(bo_dau(b.{cot}),'')");
        let bt = match self.sap.as_str() {
            "" if self.tab == "xoa" => return Ok("ORDER BY b.xoa_luc DESC, b.id DESC".into()),
            // Tab hết hạn: vừa hết hạn lên đầu.
            "" if self.tab == "het" => return Ok("ORDER BY b.ngay_het_han DESC, b.id DESC".into()),
            "" => return Ok(THU_TU.into()),
            "so_hd" | "khach_hang" | "du_an" | "ngan_hang" | "so_thu" | "ghi_chu" => chu(&self.sap),
            "loai" => format!("NULLIF(bo_dau({}),'')", danh_muc::bt_ten(danh_muc::LOAI_BAO_LANH)?),
            "phat_hanh" => "b.ngay_phat_hanh".into(),
            "gia_tri" => "b.gia_tri".into(),
            "ty_le" => "b.ty_le_ky_quy".into(),
            "ky_quy" => KY_QUY.into(),
            "het_han" => "b.ngay_het_han".into(),
            "gia_han" => "b.can_gia_han".into(),
            "nhac" => self.bt_ngay_nhac(bay_gio),
            "xoa_luc" if self.tab == "xoa" => "b.xoa_luc".into(),
            k => return Err(format!("Cột sắp xếp không hợp lệ: {k}")),
        };
        let chieu = if self.giam { "DESC" } else { "ASC" };
        // Ô trống luôn nằm cuối.
        Ok(format!("ORDER BY {bt} {chieu} NULLS LAST, b.id DESC"))
    }
}

const KY_QUY: &str = "round(b.gia_tri*b.ty_le_ky_quy/100)";

/// Mệnh đề WHERE và tham số cho tab cùng bộ lọc từng cột.
fn dieu_kien(q: &TruyVan, bay_gio: &str) -> KetQua<(String, Vec<Value>)> {
    let nay: Value = bay_gio[..10].to_string().into();
    let (dk, mut ts) = match q.tab.as_str() {
        "con" => ("b.ngay_het_han>=?", vec![nay]),
        "het" => ("b.ngay_het_han<?", vec![nay]),
        "xoa" => ("1", vec![]),
        k => return Err(format!("Tab không hợp lệ: {k}")),
    };
    let mut dk = dk.to_string();
    for (k, l) in &q.loc {
        let chu = |cot: &str, dk: &mut String, ts: &mut Vec<Value>| {
            let v = crate::excel::rut_gon(&l.chu);
            if !v.is_empty() {
                dk.push_str(&format!(" AND instr(bo_dau({cot}), ?)>0"));
                ts.push(v.into());
            }
        };
        let khoang = |bt: &str, la_so: bool, dk: &mut String, ts: &mut Vec<Value>| -> KetQua<()> {
            for (v, dau) in [(&l.tu, ">="), (&l.den, "<=")] {
                if v.is_empty() {
                    continue;
                }
                dk.push_str(&format!(" AND {bt}{dau}?"));
                ts.push(if la_so {
                    v.parse::<f64>().map_err(|_| format!("Số lọc không hợp lệ: {v}"))?.into()
                } else {
                    v.clone().into()
                });
            }
            Ok(())
        };
        match k.as_str() {
            "so_hd" => chu("b.so_hd", &mut dk, &mut ts),
            "khach_hang" => chu("b.khach_hang", &mut dk, &mut ts),
            "du_an" => chu("b.du_an", &mut dk, &mut ts),
            "loai" => {
                if let Some(ids) = &l.chon {
                    dk.push_str(&format!(" AND {}", danh_muc::dk_loc(danh_muc::LOAI_BAO_LANH, ids)?));
                }
            }
            "ngan_hang" => chu("b.ngan_hang", &mut dk, &mut ts),
            "so_thu" => chu("b.so_thu", &mut dk, &mut ts),
            "ghi_chu" => chu("b.ghi_chu", &mut dk, &mut ts),
            "gia_han" => match l.chu.as_str() {
                "co" => dk.push_str(" AND b.can_gia_han=1"),
                "khong" => dk.push_str(" AND b.can_gia_han=0"),
                _ => {}
            },
            "phat_hanh" => khoang("b.ngay_phat_hanh", false, &mut dk, &mut ts)?,
            "het_han" => khoang("b.ngay_het_han", false, &mut dk, &mut ts)?,
            "gia_tri" => khoang("b.gia_tri", true, &mut dk, &mut ts)?,
            "ty_le" => khoang("b.ty_le_ky_quy", true, &mut dk, &mut ts)?,
            "ky_quy" => khoang(KY_QUY, true, &mut dk, &mut ts)?,
            "nhac" => khoang(&q.bt_ngay_nhac(bay_gio), false, &mut dk, &mut ts)?,
            "xoa_luc" if q.tab == "xoa" => khoang("substr(b.xoa_luc,1,10)", false, &mut dk, &mut ts)?,
            _ => return Err(format!("Cột lọc không hợp lệ: {k}")),
        }
    }
    Ok((dk, ts))
}

/// Chạy `viec`, dừng giữa chừng với lỗi khi `cu` trả về true. Chỉ dùng cho việc đọc.
pub fn dung_khi<T>(
    c: &Connection,
    cu: impl Fn() -> bool + Send + 'static,
    viec: impl FnOnce() -> KetQua<T>,
) -> KetQua<T> {
    if cu() {
        return Err("Đã có lần đọc mới hơn".into());
    }
    // Gỡ cả khi `viec` panic, nếu không các lệnh sau trên cùng kết nối cũng bị dừng.
    struct Go<'a>(&'a Connection);
    impl Drop for Go<'_> {
        fn drop(&mut self) {
            self.0.progress_handler(0, None::<fn() -> bool>);
        }
    }
    let _go = Go(c);
    c.progress_handler(10_000, Some(cu));
    viec()
}

/// Bảng nguồn cho điều kiện từ `dieu_kien`. Khi có lọc thì quét thẳng cả bảng: đi theo chỉ mục
/// ngày hết hạn phải nhảy tới từng thư một, chậm hơn hơn 10 lần với sổ 1 triệu thư.
fn nguon(q: &TruyVan, dk: &str) -> String {
    // Điều kiện riêng của tab không có AND, chỉ bộ lọc mới thêm vào.
    format!("{} b{}", q.bang(), if dk.contains(" AND ") { " NOT INDEXED" } else { "" })
}

pub fn trang_danh_sach(c: &Connection, q: &TruyVan, bay_gio: &str) -> KetQua<TrangDanhSach> {
    let nay = &bay_gio[..10];
    let dem = |bang: &str, dk: &str, ts: Vec<Value>| -> KetQua<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {bang} WHERE {dk}"), params_from_iter(ts), |r| r.get(0))
            .map_err(loi)
    };
    let con = dem("bao_lanh b", "b.ngay_het_han>=?", vec![nay.to_string().into()])?;
    let het = dem("bao_lanh b", "b.ngay_het_han<?", vec![nay.to_string().into()])?;
    let xoa = dem("luu_tru", "1", vec![])?;
    let (dk, mut ts) = dieu_kien(q, bay_gio)?;
    let nguon = nguon(q, &dk);
    // Phải đọc từng thư để cộng nên luôn quét thẳng bảng. Dùng TOTAL vì SUM báo lỗi khi tràn số nguyên.
    let (tong, tong_gia_tri, tong_ky_quy): (i64, f64, f64) = c
        .query_row(
            &format!("SELECT COUNT(*), TOTAL(b.gia_tri), TOTAL({KY_QUY}) FROM {} b NOT INDEXED WHERE {dk}", q.bang()),
            params_from_iter(ts.clone()),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(loi)?;
    let so_dong = q.so_dong.clamp(1, 1000);
    let trang = q.trang.clamp(1, ((tong + so_dong - 1) / so_dong).max(1));
    ts.push(so_dong.into());
    ts.push(((trang - 1) * so_dong).into());
    let da_xoa = q.tab == "xoa";
    let them = if da_xoa { COT_DA_XOA } else { "" };
    let thu_tu = q.thu_tu(bay_gio)?;
    // Tìm id của trang trước rồi mới đọc đủ cột, để không phải ghép danh mục cho mọi thư khớp lọc.
    let dong = c
        .prepare(&format!(
            "SELECT {COT}{them} FROM {} b NOT INDEXED
             WHERE b.id IN (SELECT b.id FROM {nguon} WHERE {dk} {thu_tu} LIMIT ? OFFSET ?) {thu_tu}",
            q.bang()
        ))
        .map_err(loi)?
        .query_map(params_from_iter(ts), |r| if da_xoa { doc_dong_da_xoa(r, bay_gio) } else { doc_dong(r) })
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    let dong = if da_xoa { dong } else { kem_nhac(c, dong)? };
    Ok(TrangDanhSach { dong, trang, tong, tong_gia_tri, tong_ky_quy, con, het, xoa })
}

/// Id của mọi bản ghi khớp tab và bộ lọc, cho nút "Chọn tất cả".
pub fn loc_ids(c: &Connection, q: &TruyVan, bay_gio: &str) -> KetQua<Vec<i64>> {
    let (dk, ts) = dieu_kien(q, bay_gio)?;
    c.prepare(&format!("SELECT b.id FROM {} WHERE {dk}", nguon(q, &dk)))
        .map_err(loi)?
        .query_map(params_from_iter(ts), |r| r.get(0))
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)
}

/// Các giá trị đã dùng nhiều nhất của mỗi cột, để gợi ý khi nhập.
pub fn goi_y(c: &Connection) -> KetQua<BTreeMap<&'static str, Vec<String>>> {
    ["khach_hang", "du_an", "ngan_hang"]
        .into_iter()
        .map(|k| {
            let ds = c
                .prepare(&format!(
                    "SELECT {k} FROM bao_lanh WHERE {k}<>'' GROUP BY {k} ORDER BY COUNT(*) DESC LIMIT 200"
                ))
                .map_err(loi)?
                .query_map([], |r| r.get(0))
                .map_err(loi)?
                .collect::<Result<_, _>>()
                .map_err(loi)?;
            Ok((k, ds))
        })
        .collect()
}

/// Ngày của lần nhắc sắp tới; nếu đã qua hết thì lấy lần cuối. `ds` xếp tăng dần.
fn ngay_nhac(ds: &[Nhac], bay_gio: &str) -> Option<String> {
    ds.iter()
        .find(|n| n.thoi_diem.as_str() > bay_gio)
        .or(ds.last())
        .map(|n| n.thoi_diem[..10].to_string())
}

pub fn doc_ngay(s: &str) -> KetQua<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Ngày không hợp lệ: {s}"))
}

/// 3 lần nhắc mặc định lúc 9h: trước 12, 11 và 10 ngày. Khớp với `lichMacDinh` trong api.ts.
pub fn lich_mac_dinh(ngay_het_han: &str) -> KetQua<Vec<Nhac>> {
    lich_truoc(ngay_het_han, &[12, 11, 10])
}

fn lich_truoc(ngay_het_han: &str, so_ngay: &[i64]) -> KetQua<Vec<Nhac>> {
    let d = doc_ngay(ngay_het_han)?;
    Ok(so_ngay
        .iter()
        .map(|n| Nhac {
            thoi_diem: format!("{}T09:00", d - Duration::days(*n)),
            ..Default::default()
        })
        .collect())
}

/// Khớp với GHI_CHU_TOI_DA trong FormBaoLanh.tsx.
const GHI_CHU_TOI_DA: usize = 1000;

pub fn kiem_tra_ghi_chu(s: &str) -> KetQua<()> {
    match s.trim().chars().count() {
        n if n > GHI_CHU_TOI_DA => Err(format!("Ghi chú dài {n} ký tự, tối đa {GHI_CHU_TOI_DA}")),
        _ => Ok(()),
    }
}

fn kiem_tra(b: &BaoLanh) -> KetQua<()> {
    kiem_tra_ghi_chu(&b.ghi_chu)?;
    doc_ngay(&b.ngay_het_han).map_err(|_| "Chưa nhập ngày hết hạn hợp lệ".to_string())?;
    if let Some(d) = &b.ngay_phat_hanh {
        doc_ngay(d)?;
    }
    if b.gia_tri < 0 {
        return Err("Giá trị không được âm".into());
    }
    if !(0.0..=100.0).contains(&b.ty_le_ky_quy) {
        return Err("Tỷ lệ ký quỹ phải từ 0 đến 100%".into());
    }
    for e in &b.emails {
        crate::mail::kiem_tra_email(e)?;
    }
    Ok(())
}

/// Thêm mới (id = 0) hoặc cập nhật, kèm đồng bộ lịch nhắc.
pub fn luu(c: &mut Connection, b: &BaoLanh, bay_gio: &str) -> KetQua<i64> {
    let tx = c.transaction().map_err(loi)?;
    let id = luu_trong(&tx, b, bay_gio)?;
    tx.commit().map_err(loi)?;
    Ok(id)
}

/// Nhập từ Excel; giá trị danh mục chưa có thì được thêm luôn.
pub fn luu_nhieu(c: &mut Connection, ds: &[BaoLanh], bay_gio: &str) -> KetQua<usize> {
    let tx = c.transaction().map_err(loi)?;
    danh_muc::them_tu_excel(&tx, ds)?;
    for b in ds {
        luu_trong(&tx, b, bay_gio)?;
    }
    tx.commit().map_err(loi)?;
    Ok(ds.len())
}

fn luu_trong(c: &Connection, b: &BaoLanh, bay_gio: &str) -> KetQua<i64> {
    kiem_tra(b)?;
    let emails = serde_json::to_string(&b.emails).map_err(loi)?;
    let p = params![
        b.so_hd.trim(),
        b.khach_hang.trim(),
        b.du_an.trim(),
        b.ngan_hang.trim(),
        b.so_thu.trim(),
        b.ngay_phat_hanh,
        b.gia_tri,
        b.ty_le_ky_quy,
        b.ngay_het_han,
        b.can_gia_han,
        b.ghi_chu.trim(),
        emails,
        b.id
    ];
    let id = if b.id == 0 {
        c.execute(
            "INSERT INTO bao_lanh (so_hd, khach_hang, du_an, ngan_hang, so_thu,
                ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han,
                ghi_chu, emails)
             SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12 WHERE ?13 = 0",
            p,
        )
        .map_err(loi)?;
        c.last_insert_rowid()
    } else {
        let n = c
            .execute(
                "UPDATE bao_lanh SET so_hd=?1, khach_hang=?2, du_an=?3,
                    ngan_hang=?4, so_thu=?5, ngay_phat_hanh=?6, gia_tri=?7, ty_le_ky_quy=?8,
                    ngay_het_han=?9, can_gia_han=?10, ghi_chu=?11,
                    emails=?12 WHERE id=?13",
                p,
            )
            .map_err(loi)?;
        if n == 0 {
            return Err("Bản ghi không còn tồn tại".into());
        }
        b.id
    };

    danh_muc::luu(c, id, b)?;

    // Lịch mong muốn, mỗi thời điểm chỉ một lần nhắc.
    let mut muon: BTreeSet<String> = BTreeSet::new();
    for n in &b.nhac {
        NaiveDateTime::parse_from_str(&n.thoi_diem, DINH_DANG_GIO)
            .map_err(|_| format!("Thời gian nhắc không hợp lệ: {}", n.thoi_diem))?;
        muon.insert(n.thoi_diem.clone());
    }

    let cu: Vec<String> = c
        .prepare("SELECT thoi_diem FROM nhac WHERE bao_lanh_id=?1")
        .map_err(loi)?
        .query_map([id], |r| r.get(0))
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)?;
    for t in cu.iter().filter(|t| !muon.contains(*t)) {
        c.execute(
            "DELETE FROM nhac WHERE bao_lanh_id=?1 AND thoi_diem=?2",
            params![id, t],
        )
        .map_err(loi)?;
    }
    for t in &muon {
        // Mốc đã qua ngay từ lúc tạo thì bỏ qua. Mốc cũ giữ nguyên trạng thái để không nhắc trùng.
        let tt = if t.as_str() <= bay_gio { "bo_qua" } else { "cho" };
        c.execute(
            "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
             VALUES (?1,?2,'lich',?3,?3)
             ON CONFLICT (bao_lanh_id, thoi_diem) DO NOTHING",
            params![id, t, tt],
        )
        .map_err(loi)?;
    }
    Ok(id)
}

const COT_CHUNG: &str = "id, so_hd, khach_hang, du_an, ngan_hang, so_thu,
    ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han, ghi_chu, emails";

/// Bản ghi đã xóa được giữ chừng này ngày rồi mới xóa hẳn.
pub const NGAY_GIU: i64 = 30;

/// Chạy các câu lệnh cho từng id trong một giao dịch: xong tất cả hoặc không đổi gì.
/// Trả về số bản ghi mà câu lệnh cuối tác động.
fn tung_id(c: &mut Connection, ids: &[i64], lenh: &[String]) -> KetQua<usize> {
    let tx = c.transaction().map_err(loi)?;
    let mut n = 0;
    {
        let mut st = lenh.iter().map(|l| tx.prepare(l)).collect::<Result<Vec<_>, _>>().map_err(loi)?;
        for id in ids {
            let mut k = 0;
            for s in &mut st {
                k = s.execute([id]).map_err(loi)?;
            }
            n += k;
        }
    }
    tx.commit().map_err(loi)?;
    Ok(n)
}

/// Chuyển bản ghi cùng lịch nhắc sang bảng lưu trữ; từ đó không nhắc nữa.
pub fn xoa(c: &mut Connection, ids: &[i64], bay_gio: &str) -> KetQua<usize> {
    tung_id(
        c,
        ids,
        &[
            format!(
                "INSERT INTO luu_tru ({COT_CHUNG}, xoa_luc, nhac)
                 SELECT {COT_CHUNG}, '{bay_gio}', (SELECT json_group_array(json_object(
                    'thoi_diem', thoi_diem, 'mail_tt', mail_tt, 'mail_loi', mail_loi, 'dialog_tt', dialog_tt))
                    FROM (SELECT * FROM nhac WHERE bao_lanh_id=bao_lanh.id ORDER BY thoi_diem))
                 FROM bao_lanh WHERE id=?1"
            ),
            "DELETE FROM bao_lanh WHERE id=?1".into(),
        ],
    )
}

/// Đưa về bảng chính. Mốc nhắc trôi qua trong lúc đã xóa thì bỏ qua, không nhắc dồn.
pub fn khoi_phuc(c: &mut Connection, ids: &[i64], bay_gio: &str) -> KetQua<usize> {
    let tt = |cot: &str, xong: &str| {
        format!(
            "CASE WHEN json_extract(value,'$.{cot}') IN ({xong}) THEN json_extract(value,'$.{cot}')
             WHEN json_extract(value,'$.thoi_diem')<='{bay_gio}' THEN 'bo_qua' ELSE 'cho' END"
        )
    };
    tung_id(
        c,
        ids,
        &[
            format!("INSERT INTO bao_lanh ({COT_CHUNG}) SELECT {COT_CHUNG} FROM luu_tru WHERE id=?1"),
            format!(
                "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
                 SELECT l.id, json_extract(value,'$.thoi_diem'), 'lich', {}, {}
                 FROM luu_tru l, json_each(l.nhac) WHERE l.id=?1",
                tt("mail_tt", "'da_gui','that_bai','gop','bo_qua'"),
                tt("dialog_tt", "'da_xem','gop','bo_qua'")
            ),
            "DELETE FROM luu_tru WHERE id=?1".into(),
        ],
    )
}

pub fn xoa_vinh_vien(c: &mut Connection, ids: &[i64]) -> KetQua<usize> {
    tung_id(c, ids, &["DELETE FROM luu_tru WHERE id=?1".into()])
}

/// Xóa hẳn các bản ghi đã nằm trong lưu trữ đủ số ngày giữ.
pub fn don_luu_tru(c: &Connection, bay_gio: &str) -> KetQua<usize> {
    let moc = NaiveDateTime::parse_from_str(bay_gio, DINH_DANG_GIO).map_err(loi)? - Duration::days(NGAY_GIU);
    c.execute("DELETE FROM luu_tru WHERE xoa_luc<=?1", [moc.format(DINH_DANG_GIO).to_string()])
        .map_err(loi)
}

// ---------- Lịch nhắc ----------

/// Nếu một bản ghi có nhiều lần nhắc cùng đến hạn (ví dụ máy tắt mấy ngày) thì chỉ giữ
/// lần mới nhất. `kenh` là "mail" hoặc "dialog".
fn gop(c: &Connection, kenh: &str, dang_mo: &str, bay_gio: &str) -> KetQua<()> {
    c.execute(
        &format!(
            "UPDATE nhac SET {kenh}_tt='gop'
             WHERE {kenh}_tt IN ({dang_mo}) AND thoi_diem<=?1 AND EXISTS (
                SELECT 1 FROM nhac m WHERE m.bao_lanh_id=nhac.bao_lanh_id
                  AND m.thoi_diem<=?1 AND m.thoi_diem>nhac.thoi_diem AND m.{kenh}_tt<>'bo_qua')"
        ),
        [bay_gio],
    )
    .map(|_| ())
    .map_err(loi)
}

fn lay_nhac(c: &Connection, dieu_kien: &str, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    let hom_nay = doc_ngay(&bay_gio[..10])?;
    let mut st = c
        .prepare(&format!(
            "SELECT {COT}, n.id, n.mail_lan_thu FROM nhac n JOIN bao_lanh b ON b.id=n.bao_lanh_id
             WHERE {dieu_kien} AND n.thoi_diem<=?1 ORDER BY b.ngay_het_han, n.id"
        ))
        .map_err(loi)?;
    let ds = st
        .query_map([bay_gio], |r| {
            Ok((doc_dong(r)?, r.get(SO_COT)?, r.get(SO_COT + 1)?))
        })
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    ds.into_iter()
        .map(|(b, id, so_lan_thu)| {
            Ok(NhacDenHan {
                id,
                so_lan_thu,
                con_ngay: (doc_ngay(&b.ngay_het_han)? - hom_nay).num_days(),
                bao_lanh: b,
            })
        })
        .collect()
}

/// Các lần nhắc vừa đến giờ hiện dialog; đồng thời chuyển sang "dang_hien".
pub fn dialog_moi(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    gop(c, "dialog", "'cho','dang_hien','nhac_lai'", bay_gio)?;
    let ds = lay_nhac(
        c,
        "(n.dialog_tt='cho' OR (n.dialog_tt='nhac_lai' AND n.dialog_lai_luc<=?1))",
        bay_gio,
    )?;
    for n in &ds {
        c.execute("UPDATE nhac SET dialog_tt='dang_hien' WHERE id=?1", [n.id])
            .map_err(loi)?;
    }
    Ok(ds)
}

pub fn dialog_dang_hien(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    lay_nhac(c, "n.dialog_tt='dang_hien'", bay_gio)
}

pub fn da_xem(c: &Connection, ids: &[i64]) -> KetQua<()> {
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='da_xem' WHERE id=?1 AND dialog_tt='dang_hien'",
            [id],
        )
        .map_err(loi)?;
    }
    Ok(())
}

/// Mở chi tiết từ toast cũng tính là đã xem lần nhắc đang hiện của bản ghi đó.
pub fn da_xem_ban_ghi(c: &Connection, bao_lanh_id: i64) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET dialog_tt='da_xem' WHERE bao_lanh_id=?1 AND dialog_tt IN ('dang_hien','nhac_lai')",
        [bao_lanh_id],
    )
    .map(|_| ())
    .map_err(loi)
}

pub fn nhac_lai(c: &Connection, ids: &[i64], luc: &str) -> KetQua<()> {
    NaiveDateTime::parse_from_str(luc, DINH_DANG_GIO).map_err(loi)?;
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='nhac_lai', dialog_lai_luc=?2
             WHERE id=?1 AND dialog_tt='dang_hien'",
            params![id, luc],
        )
        .map_err(loi)?;
    }
    Ok(())
}

/// Số lần thử gửi một email, tương đương khoảng 7 ngày ứng dụng chạy liên tục.
/// Đếm theo lần thử chứ không theo ngày, để thời gian tắt máy không làm mất email.
const MAIL_THU_TOI_DA: i64 = 4 + 7 * 24;

pub fn mail_den_han(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    gop(c, "mail", "'cho','loi'", bay_gio)?;
    c.execute(
        "UPDATE nhac SET mail_tt='that_bai' WHERE mail_tt='loi' AND mail_lan_thu>=?1",
        [MAIL_THU_TOI_DA],
    )
    .map_err(loi)?;
    lay_nhac(
        c,
        "n.mail_tt IN ('cho','loi') AND (n.mail_lai_luc IS NULL OR n.mail_lai_luc<=?1)",
        bay_gio,
    )
}

pub fn mail_xong(c: &Connection, id: i64) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET mail_tt='da_gui', mail_loi=NULL, mail_lai_luc=NULL WHERE id=?1",
        [id],
    )
    .map(|_| ())
    .map_err(loi)
}

/// Ghi nhận lỗi gửi mail và hẹn thử lại, giãn dần 1, 5, 15, 30 rồi 60 phút.
pub fn mail_hong(c: &Connection, n: &NhacDenHan, ly_do: &str, bay_gio: &str) -> KetQua<()> {
    let phut = [1, 5, 15, 30]
        .get(n.so_lan_thu as usize)
        .copied()
        .unwrap_or(60);
    let lai = NaiveDateTime::parse_from_str(bay_gio, DINH_DANG_GIO).map_err(loi)?
        + Duration::minutes(phut);
    c.execute(
        "UPDATE nhac SET mail_tt='loi', mail_lan_thu=mail_lan_thu+1, mail_loi=?2, mail_lai_luc=?3
         WHERE id=?1",
        params![n.id, ly_do, lai.format(DINH_DANG_GIO).to_string()],
    )
    .map(|_| ())
    .map_err(loi)
}

/// Bỏ thời gian chờ để vòng quét kế tiếp gửi lại ngay.
pub fn mail_thu_lai_ngay(c: &Connection) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET mail_lan_thu=0, mail_lai_luc=NULL WHERE mail_tt='loi'",
        [],
    )
    .map(|_| ())
    .map_err(loi)
}

#[derive(Serialize)]
pub struct MailLoi {
    pub so_luong: i64,
    pub ly_do: Option<String>,
}

pub fn mail_loi(c: &Connection) -> KetQua<MailLoi> {
    c.query_row(
        "SELECT COUNT(*), MAX(mail_loi) FROM nhac WHERE mail_tt='loi'",
        [],
        |r| {
            Ok(MailLoi {
                so_luong: r.get(0)?,
                ly_do: r.get(1)?,
            })
        },
    )
    .map_err(loi)
}

// ---------- Cài đặt ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CauHinh {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub email_gui: String,
    pub ten_gui: String,
    pub email_nhan: Vec<String>,
    /// "dmy", "mdy" hoặc "ymd".
    pub dinh_dang_ngay: String,
    pub tu_khoi_dong: bool,
    /// Task Scheduler mở lại ứng dụng nếu nó đang tắt. Cấu hình lưu từ bản cũ chưa có mục này.
    #[serde(default = "dung")]
    pub tu_mo_lai: bool,
    /// Chỉ để giao diện biết đã lưu mật khẩu hay chưa; mật khẩu không bao giờ trả ra ngoài.
    #[serde(default)]
    pub co_mat_khau: bool,
}

fn dung() -> bool {
    true
}

pub fn doc_khoa(c: &Connection, khoa: &str) -> KetQua<Option<String>> {
    c.query_row("SELECT gia_tri FROM cai_dat WHERE khoa=?1", [khoa], |r| {
        r.get(0)
    })
    .optional()
    .map_err(loi)
}

pub fn ghi_khoa(c: &Connection, khoa: &str, gia_tri: &str) -> KetQua<()> {
    c.execute(
        "INSERT INTO cai_dat VALUES (?1,?2)
         ON CONFLICT (khoa) DO UPDATE SET gia_tri=excluded.gia_tri",
        params![khoa, gia_tri],
    )
    .map(|_| ())
    .map_err(loi)
}

pub fn doc_cau_hinh(c: &Connection) -> KetQua<CauHinh> {
    if let Some(s) = doc_khoa(c, "cau_hinh")? {
        return serde_json::from_str(&s).map_err(loi);
    }
    Ok(CauHinh {
        smtp_host: "smtp.gmail.com".into(),
        smtp_port: 587,
        email_gui: String::new(),
        ten_gui: "Nhắc hạn thư bảo lãnh".into(),
        email_nhan: vec![],
        dinh_dang_ngay: "dmy".into(),
        tu_khoi_dong: true,
        tu_mo_lai: true,
        co_mat_khau: false,
    })
}

pub fn ghi_cau_hinh(c: &Connection, h: &CauHinh) -> KetQua<()> {
    ghi_khoa(c, "cau_hinh", &serde_json::to_string(h).map_err(loi)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kho() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        khoi_tao(&c).unwrap();
        c
    }

    fn mau() -> BaoLanh {
        BaoLanh {
            so_thu: "MD1".into(),
            ngay_het_han: "2027-01-20".into(),
            nhac: lich_truoc("2027-01-20", &[3, 1, 0]).unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn mac_dinh_ba_lan_luc_9h() {
        let t: Vec<_> = lich_mac_dinh("2027-01-20").unwrap().into_iter().map(|n| n.thoi_diem).collect();
        assert_eq!(t, ["2027-01-08T09:00", "2027-01-09T09:00", "2027-01-10T09:00"]);
    }

    #[test]
    fn nhac_dung_gio_va_khong_trung() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T08:59").unwrap().is_empty());
        let ds = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        assert_eq!((ds.len(), ds[0].con_ngay), (1, 3));
        assert!(dialog_moi(&c, "2027-01-17T09:01").unwrap().is_empty());
        assert_eq!(dialog_dang_hien(&c, "2027-01-17T09:01").unwrap().len(), 1);
        da_xem(&c, &[ds[0].id]).unwrap();
        assert!(dialog_dang_hien(&c, "2027-01-17T09:01").unwrap().is_empty());
    }

    #[test]
    fn mail_loi_chi_gui_lai_mail() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-17T09:00";
        let d = dialog_moi(&c, t).unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        let m = mail_den_han(&c, t).unwrap();
        mail_hong(&c, &m[0], "mất mạng", t).unwrap();
        assert!(mail_den_han(&c, t).unwrap().is_empty());
        assert_eq!(mail_loi(&c).unwrap().so_luong, 1);
        let m = mail_den_han(&c, "2027-01-17T09:01").unwrap();
        assert_eq!(m.len(), 1);
        assert!(dialog_moi(&c, "2027-01-17T09:01").unwrap().is_empty());
        mail_xong(&c, m[0].id).unwrap();
        assert!(mail_den_han(&c, "2027-01-17T10:00").unwrap().is_empty());
    }

    #[test]
    fn may_tat_nhieu_ngay_chi_nhac_mot_lan() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-22T10:00";
        let d = dialog_moi(&c, t).unwrap();
        assert_eq!((d.len(), d[0].con_ngay), (1, -2));
        assert_eq!(mail_den_han(&c, t).unwrap().len(), 1);
    }

    #[test]
    fn may_tat_lau_mo_lai_chua_co_mang_van_gui_bu() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        // Mở máy sau 12 ngày, lần gửi đầu hỏng vì chưa có mạng.
        let t = "2027-02-01T08:00";
        let m = mail_den_han(&c, t).unwrap();
        assert_eq!(m.len(), 1);
        mail_hong(&c, &m[0], "mất mạng", t).unwrap();
        assert_eq!(mail_den_han(&c, "2027-02-01T08:01").unwrap().len(), 1);
        // Tắt máy thêm 10 ngày khi email còn lỗi: mở lại vẫn gửi tiếp.
        let t = "2027-02-11T08:00";
        let m = mail_den_han(&c, t).unwrap();
        assert_eq!(m.len(), 1);
        // Hỏng quá số lần cho phép thì mới ngừng.
        c.execute("UPDATE nhac SET mail_lan_thu=?1 WHERE id=?2", params![MAIL_THU_TOI_DA, m[0].id]).unwrap();
        assert!(mail_den_han(&c, t).unwrap().is_empty());
    }

    #[test]
    fn ngay_nhac_lay_lan_sap_toi() {
        let ds = mau().nhac;
        assert_eq!(ngay_nhac(&ds, "2027-01-17T09:00").unwrap(), "2027-01-19");
        assert_eq!(ngay_nhac(&ds, "2027-02-01T09:00").unwrap(), "2027-01-20");
        assert!(ngay_nhac(&[], "2027-02-01T09:00").is_none());
    }

    #[test]
    fn cau_hinh_ban_cu_mac_dinh_tu_mo_lai() {
        let c = kho();
        let mut v = serde_json::to_value(doc_cau_hinh(&c).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("tu_mo_lai");
        ghi_khoa(&c, "cau_hinh", &v.to_string()).unwrap();
        assert!(doc_cau_hinh(&c).unwrap().tu_mo_lai);
    }

    #[test]
    fn loc_va_phan_trang() {
        let mut c = kho();
        for i in 0..25 {
            let b = BaoLanh {
                so_thu: format!("T{i}"),
                khach_hang: if i % 2 == 0 { "Hòa Bình" } else { "Đông Á" }.into(),
                gia_tri: i * 100,
                ty_le_ky_quy: 10.0,
                can_gia_han: i < 5,
                ..mau()
            };
            luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        }
        let q = |tab: &str, trang, loc: &[(&str, &str, &str, &str)]| TruyVan {
            tab: tab.into(),
            sap: String::new(),
            giam: false,
            trang,
            so_dong: 10,
            loc: loc
                .iter()
                .map(|(k, chu, tu, den)| {
                    (k.to_string(), Loc { chu: chu.to_string(), tu: tu.to_string(), den: den.to_string(), chon: None })
                })
                .collect(),
        };
        let xem = |q: TruyVan, t: &str| trang_danh_sach(&c, &q, t).unwrap();
        let t = "2027-01-18T10:00";
        let r = xem(q("con", 99, &[]), t);
        assert_eq!((r.tong, r.trang, r.dong.len(), r.con, r.het), (25, 3, 5, 25, 0));
        assert_eq!(r.dong[0].nhac.len(), 3);
        // Tổng tính trên cả tab chứ không chỉ 5 dòng của trang này, và theo bộ lọc.
        assert_eq!((r.tong_gia_tri, r.tong_ky_quy), (30000.0, 3000.0));
        let r = xem(q("con", 1, &[("gia_tri", "", "500", "700")]), t);
        assert_eq!((r.tong_gia_tri, r.tong_ky_quy), (1800.0, 180.0));
        let r = xem(q("het", 1, &[]), t);
        assert_eq!((r.tong_gia_tri, r.tong_ky_quy), (0.0, 0.0));
        // Đúng ngày hết hạn vẫn còn hạn, hôm sau mới hết.
        assert_eq!(xem(q("con", 1, &[]), "2027-01-20T23:59").tong, 25);
        assert_eq!(xem(q("het", 1, &[]), "2027-01-21T00:00").tong, 25);
        assert_eq!(xem(q("con", 1, &[("khach_hang", "dong a", "", "")]), t).tong, 12);
        assert_eq!(xem(q("con", 1, &[("gia_tri", "", "500", "700"), ("khach_hang", "HOA", "", "")]), t).tong, 1);
        assert_eq!(xem(q("con", 1, &[("ky_quy", "", "", "20")]), t).tong, 3);
        assert_eq!(xem(q("con", 1, &[("gia_han", "co", "", "")]), t).tong, 5);
        assert_eq!(xem(q("con", 1, &[("nhac", "", "2027-01-19", "2027-01-19")]), t).tong, 25);
        assert_eq!(xem(q("con", 1, &[("nhac", "", "2027-01-20", "")]), t).tong, 0);
        assert_eq!(xem(q("con", 1, &[("so_thu", "%' OR 1=1", "", "")]), t).tong, 0);
        let sap = |sap: &str, giam| {
            let r = xem(TruyVan { sap: sap.into(), giam, ..q("con", 1, &[]) }, t);
            (r.dong[0].khach_hang.clone(), r.dong[0].gia_tri)
        };
        assert_eq!(sap("gia_tri", false).1, 0);
        assert_eq!(sap("gia_tri", true).1, 2400);
        assert_eq!(sap("khach_hang", false).0, "Đông Á");
        assert_eq!(sap("khach_hang", true).0, "Hòa Bình");
        let ten = ["so_hd", "du_an", "loai", "ngan_hang", "so_thu", "phat_hanh", "ty_le", "ky_quy", "het_han", "gia_han", "nhac", "ghi_chu"];
        for k in ten {
            for tab in ["con", "het", "xoa"] {
                trang_danh_sach(&c, &TruyVan { sap: k.into(), ..q(tab, 1, &[]) }, t).unwrap();
            }
        }
        assert!(trang_danh_sach(&c, &TruyVan { sap: "id; DROP".into(), ..q("con", 1, &[]) }, t).is_err());
        assert_eq!(loc_ids(&c, &q("con", 1, &[]), t).unwrap().len(), 25);
        assert_eq!(goi_y(&c).unwrap()["khach_hang"], ["Hòa Bình", "Đông Á"]);
    }

    #[test]
    fn dung_truy_van_cu_roi_van_dung_tiep() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let c = kho();
        let dai = || {
            c.query_row(
                "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM t WHERE n<300000) SELECT COUNT(*) FROM t",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(loi)
        };
        let cu = Arc::new(AtomicBool::new(false));
        let co = cu.clone();
        let r = dung_khi(&c, move || co.load(Ordering::Relaxed), || {
            cu.store(true, Ordering::Relaxed);
            dai()
        });
        assert!(r.is_err());
        assert!(dung_khi(&c, || true, || -> KetQua<()> { panic!("không được chạy") }).is_err());
        // Gỡ xong thì kết nối dùng bình thường.
        assert_eq!(dai().unwrap(), 300000);
        assert_eq!(dung_khi(&c, || false, dai).unwrap(), 300000);
    }

    #[test]
    fn ghi_chu_toi_da_1000_ky_tu() {
        let mut c = kho();
        let mut luu_dai = |n: usize| {
            let b = BaoLanh { ghi_chu: format!(" {}\n", "ữ".repeat(n)), ..mau() };
            luu(&mut c, &b, "2027-01-01T08:00")
        };
        assert!(luu_dai(1000).is_ok());
        assert!(luu_dai(1001).unwrap_err().contains("1001"));
    }

    #[test]
    fn mac_dinh_gan_han_nhat_len_dau() {
        let mut c = kho();
        for d in ["2027-03-01", "2027-01-05", "2027-01-20", "2026-12-01", "2027-01-10"] {
            let b = BaoLanh { ngay_het_han: d.into(), nhac: vec![], ..mau() };
            luu(&mut c, &b, "2026-11-01T08:00").unwrap();
        }
        let xem = |tab: &str| -> Vec<String> {
            let q = TruyVan { tab: tab.into(), so_dong: 10, ..Default::default() };
            let r = trang_danh_sach(&c, &q, "2027-01-10T08:00").unwrap();
            r.dong.into_iter().map(|b| b.ngay_het_han).collect()
        };
        assert_eq!(xem("con"), ["2027-01-10", "2027-01-20", "2027-03-01"]);
        assert_eq!(xem("het"), ["2027-01-05", "2026-12-01"]);
    }

    #[test]
    fn xoa_khoi_phuc_va_tu_don() {
        let mut c = kho();
        let mut b = mau();
        b.ghi_chu = "giữ nguyên".into();
        b.emails = vec!["a@b.vn".into()];
        let id = luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        let truoc = danh_sach(&c).unwrap();

        assert_eq!(xoa(&mut c, &[id], "2027-01-17T10:00").unwrap(), 1);
        assert!(danh_sach(&c).unwrap().is_empty());
        // Đã xóa thì không nhắc.
        assert!(dialog_moi(&c, "2027-01-19T09:00").unwrap().is_empty());
        assert!(mail_den_han(&c, "2027-01-19T09:00").unwrap().is_empty());
        let q = TruyVan { tab: "xoa".into(), trang: 1, so_dong: 10, ..Default::default() };
        let r = trang_danh_sach(&c, &q, "2027-01-19T09:00").unwrap();
        assert_eq!((r.tong, r.xoa, r.dong[0].nhac.len()), (1, 1, 3));
        assert_eq!((r.tong_gia_tri, r.tong_ky_quy), (0.0, 0.0));
        assert_eq!(r.dong[0].xoa_luc.as_deref(), Some("2027-01-17T10:00"));
        assert_eq!(r.dong[0].ngay_nhac_gia_han.as_deref(), Some("2027-01-20"));
        // Xem chi tiết thư đã xóa cũng có đủ lịch nhắc.
        let ct = &theo_ids(&c, &[id], true).unwrap()[0];
        assert_eq!((ct.nhac.len(), ct.xoa_luc.is_some(), ct.ghi_chu.as_str()), (3, true, "giữ nguyên"));

        assert_eq!(khoi_phuc(&mut c, &[id], "2027-01-19T10:00").unwrap(), 1);
        let sau = danh_sach(&c).unwrap();
        assert_eq!((sau[0].id, &sau[0].ghi_chu, &sau[0].emails), (truoc[0].id, &truoc[0].ghi_chu, &truoc[0].emails));
        let tt: Vec<_> = sau[0].nhac.iter().map(|n| n.dialog_tt.as_str()).collect();
        assert_eq!(tt, ["da_xem", "bo_qua", "cho"]);
        assert_eq!(dialog_moi(&c, "2027-01-20T09:00").unwrap().len(), 1);

        xoa(&mut c, &[id], "2027-02-01T10:00").unwrap();
        assert_eq!(don_luu_tru(&c, "2027-03-03T09:59").unwrap(), 0);
        assert_eq!(don_luu_tru(&c, "2027-03-03T10:00").unwrap(), 1);
        let id = luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        xoa(&mut c, &[id], "2027-01-02T08:00").unwrap();
        assert_eq!(xoa_vinh_vien(&mut c, &[id]).unwrap(), 1);
        assert_eq!(khoi_phuc(&mut c, &[id], "2027-01-02T08:00").unwrap(), 0);
    }

    #[test]
    fn nhac_lai_sau() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        nhac_lai(&c, &[d[0].id], "2027-01-17T09:30").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T09:29").unwrap().is_empty());
        assert_eq!(dialog_moi(&c, "2027-01-17T09:30").unwrap().len(), 1);
    }

    #[test]
    fn sua_ban_ghi_giu_trang_thai_va_doi_lich() {
        let mut c = kho();
        let mut b = mau();
        b.nhac.push(Nhac { thoi_diem: "2027-01-11T09:00".into(), ..Default::default() });
        b.id = luu(&mut c, &b, "2027-01-12T08:00").unwrap();
        let ds = danh_sach(&c).unwrap();
        assert_eq!(ds[0].nhac.len(), 4);
        assert_eq!(ds[0].nhac[0].dialog_tt, "bo_qua"); // mốc đã qua lúc tạo
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        // Lưu lại không đổi lịch: không nhắc lại lần đã xem.
        luu(&mut c, &b, "2027-01-17T09:05").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T09:06").unwrap().is_empty());
        // Gia hạn: lịch cũ bị thay hết.
        b.ngay_het_han = "2027-06-20".into();
        b.nhac = lich_mac_dinh(&b.ngay_het_han).unwrap();
        luu(&mut c, &b, "2027-01-17T09:10").unwrap();
        assert!(dialog_moi(&c, "2027-01-20T09:00").unwrap().is_empty());
        assert_eq!(danh_sach(&c).unwrap()[0].nhac.len(), 3);
        assert_eq!(xoa(&mut c, &[b.id, 999], "2027-01-17T09:20").unwrap(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM nhac", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
