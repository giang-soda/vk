//! Các lệnh giao diện gọi xuống.

use crate::db::{self, bay_gio, BaoLanh, CauHinh, KetQua, MailLoi, NhacDenHan, TrangDanhSach, TruyVan};
use crate::danh_muc::{self, DanhMuc};
use crate::{excel, khoi_dong, lich, mail, Kho};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

/// Báo giao diện tải lại và cho lịch quét ngay.
fn da_doi(app: &AppHandle) {
    let _ = app.emit("du-lieu-doi", ());
    app.state::<lich::DanhThuc>().goi();
    lich::hien_cua_so_nhac(app);
}

/// `lan` tăng dần theo từng lần gọi. Có lần mới hơn thì lần cũ dừng ngay, kể cả đang chạy dở,
/// để gõ lọc liên tục trên sổ lớn không phải đợi lần lượt từng truy vấn.
#[tauri::command(async)]
pub fn danh_sach(kho: State<Kho>, q: TruyVan, lan: i64) -> KetQua<TrangDanhSach> {
    static MOI_NHAT: AtomicI64 = AtomicI64::new(0);
    MOI_NHAT.fetch_max(lan, Ordering::Relaxed);
    let c = kho.khoa();
    db::dung_khi(&c, move || lan < MOI_NHAT.load(Ordering::Relaxed), || db::trang_danh_sach(&c, &q, &bay_gio()))
}

#[tauri::command(async)]
pub fn loc_ids(kho: State<Kho>, q: TruyVan) -> KetQua<Vec<i64>> {
    db::loc_ids(&kho.khoa(), &q, &bay_gio())
}

#[tauri::command(async)]
pub fn theo_ids(kho: State<Kho>, ids: Vec<i64>, daxoa: bool) -> KetQua<Vec<BaoLanh>> {
    db::theo_ids(&kho.khoa(), &ids, daxoa)
}

#[tauri::command(async)]
pub fn goi_y(kho: State<Kho>) -> KetQua<BTreeMap<&'static str, Vec<String>>> {
    db::goi_y(&kho.khoa())
}

/// `dem`: đếm cả số thư đang dùng từng giá trị, chỉ trang Danh mục cần.
#[tauri::command(async)]
pub fn ds_danh_muc(kho: State<Kho>, dem: bool) -> KetQua<Vec<DanhMuc>> {
    danh_muc::tat_ca(&kho.khoa(), dem)
}

#[tauri::command(async)]
pub fn them_gia_tri(app: AppHandle, kho: State<Kho>, khoa: String, ten: String) -> KetQua<i64> {
    let id = danh_muc::them(&kho.khoa(), &khoa, &ten)?;
    da_doi(&app);
    Ok(id)
}

#[tauri::command(async)]
pub fn doi_ten_gia_tri(app: AppHandle, kho: State<Kho>, id: i64, ten: String) -> KetQua<()> {
    danh_muc::doi_ten(&kho.khoa(), id, &ten)?;
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn xoa_gia_tri(app: AppHandle, kho: State<Kho>, id: i64) -> KetQua<()> {
    danh_muc::xoa(&kho.khoa(), id)?;
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn dat_kieu_danh_muc(app: AppHandle, kho: State<Kho>, khoa: String, nhieu: bool) -> KetQua<()> {
    danh_muc::dat_kieu(&kho.khoa(), &khoa, nhieu)?;
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn luu_bao_lanh(app: AppHandle, kho: State<Kho>, b: BaoLanh) -> KetQua<i64> {
    let id = db::luu(&mut kho.khoa(), &b, &bay_gio())?;
    da_doi(&app);
    Ok(id)
}

#[tauri::command(async)]
pub fn xoa_bao_lanh(app: AppHandle, kho: State<Kho>, ids: Vec<i64>) -> KetQua<usize> {
    let n = db::xoa(&mut kho.khoa(), &ids, &bay_gio())?;
    da_doi(&app);
    Ok(n)
}

#[tauri::command(async)]
pub fn khoi_phuc(app: AppHandle, kho: State<Kho>, ids: Vec<i64>) -> KetQua<usize> {
    let n = db::khoi_phuc(&mut kho.khoa(), &ids, &bay_gio())?;
    da_doi(&app);
    Ok(n)
}

#[tauri::command(async)]
pub fn xoa_vinh_vien(app: AppHandle, kho: State<Kho>, ids: Vec<i64>) -> KetQua<usize> {
    let n = db::xoa_vinh_vien(&mut kho.khoa(), &ids)?;
    da_doi(&app);
    Ok(n)
}

/// Bản ghi cần mở do người dùng bấm toast; mỗi lần bấm chỉ trả về một lần.
#[tauri::command(async)]
pub fn lay_can_mo(cho: State<crate::CanMo>) -> Option<i64> {
    cho.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[tauri::command(async)]
pub fn mo_chi_tiet(app: AppHandle, id: i64) {
    crate::mo_ban_ghi(&app, id);
}

#[tauri::command(async)]
pub fn nhac_dang_hien(app: AppHandle) -> KetQua<Vec<NhacDenHan>> {
    lich::dang_hien(&app)
}

fn tat_nhac_thu(app: &AppHandle, ids: &[i64]) {
    if ids.contains(&lich::NhacThu::ID) {
        app.state::<lich::NhacThu>().tat();
    }
}

#[tauri::command(async)]
pub fn da_xem(app: AppHandle, kho: State<Kho>, ids: Vec<i64>) -> KetQua<()> {
    db::da_xem(&kho.khoa(), &ids)?;
    tat_nhac_thu(&app, &ids);
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn nhac_lai(app: AppHandle, kho: State<Kho>, ids: Vec<i64>, luc: String) -> KetQua<()> {
    db::nhac_lai(&kho.khoa(), &ids, &luc)?;
    tat_nhac_thu(&app, &ids);
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn mail_loi(kho: State<Kho>) -> KetQua<MailLoi> {
    db::mail_loi(&kho.khoa())
}

#[tauri::command(async)]
pub fn gui_lai_mail(app: AppHandle, kho: State<Kho>) -> KetQua<()> {
    db::mail_thu_lai_ngay(&kho.khoa())?;
    da_doi(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn doc_cau_hinh(kho: State<Kho>) -> KetQua<CauHinh> {
    let mut h = db::doc_cau_hinh(&kho.khoa())?;
    h.co_mat_khau = mail::co_mat_khau();
    h.tu_khoi_dong = h.tu_khoi_dong && !khoi_dong::bi_task_manager_tat();
    Ok(h)
}

/// `matkhau` rỗng nghĩa là giữ mật khẩu đã lưu.
#[tauri::command(async)]
pub fn luu_cau_hinh(app: AppHandle, kho: State<Kho>, mut h: CauHinh, matkhau: String) -> KetQua<()> {
    h.smtp_host = h.smtp_host.trim().into();
    h.email_gui = h.email_gui.trim().into();
    if h.smtp_host.is_empty() {
        return Err("Chưa nhập máy chủ SMTP".into());
    }
    if !h.email_gui.is_empty() {
        mail::kiem_tra_email(&h.email_gui)?;
    }
    for e in &h.email_nhan {
        mail::kiem_tra_email(e)?;
    }
    if !matkhau.trim().is_empty() {
        mail::luu_mat_khau(&matkhau)?;
    }
    khoi_dong::dat(h.tu_khoi_dong, true)?;
    {
        let c = kho.khoa();
        db::ghi_cau_hinh(&c, &h)?;
        db::mail_thu_lai_ngay(&c)?;
    }
    da_doi(&app);
    crate::dat_tu_mo_lai(&app)
}

#[tauri::command(async)]
pub fn gui_mail_thu(kho: State<Kho>) -> KetQua<String> {
    let h = db::doc_cau_hinh(&kho.khoa())?;
    let chu = "Đây là email thử. Cấu hình gửi mail của Soda - Sổ theo dõi thư bảo lãnh đang hoạt động.";
    mail::gui(&h, &h.email_nhan, "[Nhắc bảo lãnh] Email thử", chu.into(), format!("<p>{chu}</p>"))?;
    Ok(h.email_nhan.join(", "))
}

#[tauri::command(async)]
pub fn thong_bao_thu(app: AppHandle) -> KetQua<()> {
    lich::thong_bao_thu(&app)
}

#[tauri::command(async)]
pub fn doc_excel(kho: State<Kho>, path: String) -> KetQua<excel::KetQuaDoc> {
    let (da_co, dd, dm) = {
        let c = kho.khoa();
        (db::danh_sach(&c)?, db::doc_cau_hinh(&c)?.dinh_dang_ngay, danh_muc::tat_ca(&c, false)?)
    };
    excel::doc(&path, &da_co, &dd, &dm)
}

#[tauri::command(async)]
pub fn nhap_excel(app: AppHandle, kho: State<Kho>, mut ds: Vec<BaoLanh>, macdinh: bool) -> KetQua<usize> {
    for b in &mut ds {
        b.id = 0;
        if macdinh {
            b.nhac.extend(db::lich_mac_dinh(&b.ngay_het_han)?);
        }
    }
    let n = db::luu_nhieu(&mut kho.khoa(), &ds, &bay_gio())?;
    da_doi(&app);
    Ok(n)
}

/// `phamvi`: "tat_ca", "con", "het" hoặc "chon" (chỉ các bản ghi trong `ids`).
#[tauri::command(async)]
pub fn xuat_excel(kho: State<Kho>, path: String, phamvi: String, ids: Vec<i64>) -> KetQua<usize> {
    let (mut ds, dd) = {
        let c = kho.khoa();
        (db::danh_sach(&c)?, db::doc_cau_hinh(&c)?.dinh_dang_ngay)
    };
    let ids: HashSet<i64> = ids.into_iter().collect();
    let nay = bay_gio()[..10].to_string();
    ds.retain(|b| match phamvi.as_str() {
        "tat_ca" => true,
        "con" => b.ngay_het_han >= nay,
        "het" => b.ngay_het_han < nay,
        _ => ids.contains(&b.id),
    });
    // Cùng thứ tự với giao diện: còn hạn trước, rồi tới các thư vừa hết hạn.
    let (mut ds, mut het): (Vec<_>, Vec<_>) = ds.into_iter().partition(|b| b.ngay_het_han >= nay);
    het.sort_by(|a, b| b.ngay_het_han.cmp(&a.ngay_het_han));
    ds.extend(het);
    excel::xuat(&path, &ds, &dd)?;
    Ok(ds.len())
}

/// Mở thư mục chứa file vừa xuất và chọn sẵn file đó.
#[tauri::command(async)]
pub fn mo_thu_muc(path: String) -> KetQua<()> {
    use std::os::windows::process::CommandExt;
    // Explorer không báo lỗi khi file không còn, chỉ mở một thư mục khác.
    if !std::path::Path::new(&path).is_file() {
        return Err("Không tìm thấy file. Có thể file đã bị xóa, đổi tên hoặc chuyển đi nơi khác.".into());
    }
    // Explorer chỉ hiểu dấu nháy bao riêng đường dẫn nên phải dùng raw_arg.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map_err(|e| format!("Không mở được thư mục: {e}"))?;
    Ok(())
}
