import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";
import { type CauHinh, goi, hienNgay, laEmail } from "./api";
import { LOI_FORM, LoiForm, OEmail, Truong, toiOSai } from "./chung";

export function TrangCauHinh(p: { cauHinh: CauHinh; onLuu: () => Promise<void>; bao: (s: string) => void }) {
  const [h, setH] = useState(p.cauHinh);
  const [mk, setMk] = useState("");
  const [nhanHong, setNhanHong] = useState(false);
  const [cham, setCham] = useState<Record<string, boolean>>({});
  /** Nút vừa bấm: gửi thử cần đủ thông tin mail, chỉ lưu thì không. */
  const [daBam, setDaBam] = useState<"" | "luu" | "thu">("");
  const [loiLuu, setLoiLuu] = useState("");
  const [ban, setBan] = useState("");
  const [phienBan, setPhienBan] = useState("");
  useEffect(() => {
    getVersion().then(setPhienBan, () => {});
  }, []);
  const dat = (x: Partial<CauHinh>) => setH((c) => ({ ...c, ...x }));

  const kiemTra = (thu: boolean) => {
    const l: Record<string, string> = {};
    const gui = h.email_gui.trim();
    if (!h.smtp_host.trim()) l.host = "Chưa nhập máy chủ SMTP";
    if (!(h.smtp_port > 0 && h.smtp_port < 65536)) l.port = "Cổng phải từ 1 đến 65535";
    if (gui && !laEmail(gui)) l.gui = `Email không hợp lệ: ${gui}`;
    if (thu && !gui) l.gui = "Chưa nhập email gửi";
    if (thu && !mk.trim() && !h.co_mat_khau) l.mk = "Chưa nhập mật khẩu ứng dụng";
    if (thu && !h.email_nhan.length) l.nhan = "Chưa có email nhận";
    return l;
  };
  const loi = kiemTra(daBam === "thu");
  const coLoi = Object.keys(loi).length > 0 || nhanHong;
  const xem = (k: string) => (daBam || cham[k] ? loi[k] : undefined);
  const roi = (k: string) => ({ onBlur: () => setCham((c) => ({ ...c, [k]: true })) });

  const luu = async (thu: boolean) => {
    setLoiLuu("");
    setDaBam(thu ? "thu" : "luu");
    if (Object.keys(kiemTra(thu)).length || nhanHong) return toiOSai();
    setBan(thu ? "Đang gửi thử…" : "Đang lưu…");
    let daLuu = false;
    try {
      await goi("luu_cau_hinh", { h, matkhau: mk });
      daLuu = true;
      if (mk.trim()) dat({ co_mat_khau: true });
      setMk("");
      await p.onLuu();
      p.bao(thu ? `Đã gửi email thử tới ${await goi<string>("gui_mail_thu")}` : "Đã lưu cấu hình");
      setDaBam("");
    } catch (e) {
      setLoiLuu(daLuu ? `Đã lưu cấu hình nhưng gửi thử không được. ${e}` : `Không lưu được: ${e}`);
    }
    setBan("");
  };

  return (
    <main className="cau-hinh">
      <section>
        <h2>Email gửi thông báo</h2>
        <div className="luoi hai">
          <Truong nhan="Máy chủ SMTP" loi={xem("host")}>
            <input value={h.smtp_host} onChange={(e) => dat({ smtp_host: e.target.value })} {...roi("host")} />
          </Truong>
          <Truong nhan="Cổng" loi={xem("port")} goiY="Gmail: smtp.gmail.com, cổng 587 hoặc 465">
            <input inputMode="numeric" value={h.smtp_port || ""} onChange={(e) => dat({ smtp_port: Number(e.target.value.replace(/\D/g, "")) })} {...roi("port")} />
          </Truong>
          <Truong nhan="Email gửi" loi={xem("gui")}>
            <input placeholder="tenban@gmail.com" value={h.email_gui} onChange={(e) => dat({ email_gui: e.target.value })} {...roi("gui")} />
          </Truong>
          <Truong nhan="Tên người gửi">
            <input value={h.ten_gui} onChange={(e) => dat({ ten_gui: e.target.value })} />
          </Truong>
          <Truong
            ca
            nhan="Mật khẩu ứng dụng"
            loi={xem("mk")}
            goiY="Đây không phải mật khẩu đăng nhập Gmail. Bật Xác minh 2 bước cho tài khoản Google, rồi tạo tại myaccount.google.com/apppasswords. Mật khẩu được lưu trong Windows Credential Manager."
          >
            <input
              type="password"
              autoComplete="off"
              placeholder={h.co_mat_khau ? "Đã lưu. Để trống nếu không đổi" : "16 ký tự do Google cấp"}
              value={mk}
              onChange={(e) => setMk(e.target.value)}
            />
          </Truong>
        </div>
      </section>

      <section>
        <h2>Email nhận mặc định</h2>
        <OEmail
          nhan="Mọi thông báo đều gửi tới các email này"
          loi={xem("nhan")}
          giaTri={h.email_nhan}
          onDoi={(email_nhan) => dat({ email_nhan })}
          onSai={setNhanHong}
        />
      </section>

      <section>
        <h2>Ứng dụng</h2>
        <label className="chon">
          <input type="checkbox" checked={h.tu_khoi_dong} onChange={(e) => dat({ tu_khoi_dong: e.target.checked })} />
          Tự khởi chạy cùng Windows (chạy ẩn dưới khay hệ thống)
        </label>
        <div className="truong">
          <label className="chon">
            <input type="checkbox" checked={h.tu_mo_lai} onChange={(e) => dat({ tu_mo_lai: e.target.checked })} />
            Tự mở lại ứng dụng nếu bị tắt
          </label>
          <small className="thut">
            Task Scheduler của Windows kiểm tra mỗi 15 phút. Nếu ứng dụng đang tắt, kể cả khi bạn chọn Thoát, nó sẽ được
            mở lại và chạy ẩn dưới khay hệ thống để không bỏ sót lịch nhắc. Bỏ chọn nếu muốn tắt hẳn ứng dụng.
          </small>
        </div>
        <label className="truong hep">
          <span>Định dạng ngày</span>
          <select value={h.dinh_dang_ngay} onChange={(e) => dat({ dinh_dang_ngay: e.target.value as CauHinh["dinh_dang_ngay"] })}>
            <option value="dmy">Ngày/tháng/năm, ví dụ {hienNgay("2027-01-20", "dmy")}</option>
            <option value="ymd">Năm-tháng-ngày, ví dụ {hienNgay("2027-01-20", "ymd")}</option>
            <option value="mdy">Tháng/ngày/năm, ví dụ {hienNgay("2027-01-20", "mdy")}</option>
          </select>
        </label>
      </section>

      <div className="hang">
        <LoiForm loi={daBam && coLoi ? LOI_FORM : loiLuu} />
        <button className="chinh" disabled={!!ban} onClick={() => luu(false)}>Lưu cấu hình</button>
        <button disabled={!!ban} onClick={() => luu(true)}>Lưu và gửi email thử</button>
        <small role="status">{ban}</small>
      </div>

      {phienBan && <small>Phiên bản {phienBan}</small>}
    </main>
  );
}
