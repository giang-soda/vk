//! Hai tác vụ nền quét SQLite mỗi 30 giây: một cho dialog/toast, một cho email.
//! Tách riêng để mạng chậm không làm trễ thông báo trên màn hình.

use crate::db::{self, bay_gio, KetQua};
use crate::{mail, thong_bao, Kho};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, UserAttentionType};

const CHU_KY: Duration = Duration::from_secs(30);

/// Đánh thức cả hai vòng quét ngay thay vì đợi hết 30 giây.
pub struct DanhThuc(Sender<()>, Sender<()>);

impl DanhThuc {
    pub fn goi(&self) {
        let _ = self.0.send(());
        let _ = self.1.send(());
    }
}

pub fn bat_dau(app: &AppHandle) -> DanhThuc {
    let (d, m) = (channel(), channel());
    chay(app.clone(), d.1, quet_dialog);
    chay(app.clone(), m.1, quet_mail);
    // Còn thông báo chưa xem từ lần chạy trước thì hiện lại.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        hien_cua_so_nhac(&app);
    });
    DanhThuc(d.0, m.0)
}

fn chay(app: AppHandle, rx: Receiver<()>, viec: fn(&AppHandle) -> KetQua<()>) {
    std::thread::spawn(move || {
        // Đợi giao diện sẵn sàng trong lần đầu.
        std::thread::sleep(Duration::from_secs(2));
        loop {
            // Một lần quét hỏng không được làm dừng việc nhắc.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| viec(&app))) {
                Ok(Err(e)) => eprintln!("Lỗi khi quét lịch: {e}"),
                Err(_) => eprintln!("Vòng quét lịch bị lỗi, sẽ thử lại"),
                _ => {}
            }
            let _ = rx.recv_timeout(CHU_KY);
            while rx.try_recv().is_ok() {}
        }
    });
}

fn quet_dialog(app: &AppHandle) -> KetQua<()> {
    let (moi, da_don) = {
        let kho = app.state::<Kho>();
        let c = kho.khoa();
        (db::dialog_moi(&c, &bay_gio())?, db::don_luu_tru(&c, &bay_gio())?)
    };
    if da_don > 0 {
        let _ = app.emit("du-lieu-doi", ());
    }
    if moi.is_empty() {
        return Ok(());
    }
    if moi.len() <= 3 {
        for n in &moi {
            thong_bao::hien(
                Some(n.bao_lanh.id),
                &format!("Thư bảo lãnh {}", mail::con_bao_nhieu(n.con_ngay)),
                &mail::ten_ngan(&n.bao_lanh),
            );
        }
    } else {
        thong_bao::hien(None, "Nhắc hạn thư bảo lãnh", &format!("Có {} thư bảo lãnh cần chú ý", moi.len()));
    }
    let _ = app.emit("du-lieu-doi", ());
    hien_cua_so_nhac(app);
    Ok(())
}

/// Hiện cửa sổ nhắc nếu còn mục chưa xem, ngược lại thì ẩn.
pub fn hien_cua_so_nhac(app: &AppHandle) {
    let con = db::dialog_dang_hien(&app.state::<Kho>().khoa(), &bay_gio()).is_ok_and(|d| !d.is_empty());
    let Some(w) = app.get_webview_window("nhac") else { return };
    if con {
        if !w.is_visible().unwrap_or(false) {
            let _ = w.center();
        }
        let _ = w.show();
        let _ = w.set_always_on_top(true);
        let _ = w.request_user_attention(Some(UserAttentionType::Critical));
    } else {
        let _ = w.hide();
    }
}

fn quet_mail(app: &AppHandle) -> KetQua<()> {
    let kho = app.state::<Kho>();
    let (h, ds) = {
        let c = kho.khoa();
        (db::doc_cau_hinh(&c)?, db::mail_den_han(&c, &bay_gio())?)
    };
    for n in &ds {
        // Không giữ khóa CSDL trong lúc gửi.
        let (tieu_de, chu, html) = mail::soan(n);
        let kq = mail::gui(&h, &mail::nguoi_nhan(&h, &n.bao_lanh), &tieu_de, chu, html);
        let c = kho.khoa();
        match kq {
            Ok(()) => db::mail_xong(&c, n.id)?,
            Err(e) => db::mail_hong(&c, n, &e, &bay_gio())?,
        }
    }
    if !ds.is_empty() {
        let _ = app.emit("du-lieu-doi", ());
    }
    Ok(())
}
