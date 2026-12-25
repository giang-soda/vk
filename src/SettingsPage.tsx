import { useState } from "react";
import { type Settings, call, formatDate, isEmail, isEmailIncomplete } from "./api";
import { FORM_ERROR, FormError, EmailInput, Field, focusFirstInvalid } from "./common";

type Action = "save" | "mail" | "windows";
const BUSY_TEXT: Record<Action, string> = { save: "Đang lưu…", mail: "Đang gửi thử…", windows: "Đang thông báo thử…" };
const TEST_ERROR = { save: "tải lại không được", mail: "gửi thử không được", windows: "thông báo thử chưa hiện đủ" };

export function SettingsPage(p: { settings: Settings; onSaved: () => Promise<void>; notify: (s: string) => void }) {
  const [h, setH] = useState(p.settings);
  const [password, setPassword] = useState("");
  const [recipientsInvalid, setRecipientsInvalid] = useState(false);
  const [touchedFields, setTouchedFields] = useState<Record<string, boolean>>({});
  /** Button just pressed: testing needs complete mail settings, saving alone does not. */
  const [submitted, setSubmitted] = useState<"" | Action>("");
  const [saveError, setSaveError] = useState("");
  const [busy, setBusy] = useState("");
  const patch = (x: Partial<Settings>) => setH((c) => ({ ...c, ...x }));

  const validate = (testing: boolean) => {
    const l: Record<string, string> = {};
    const sender = h.sender_email.trim();
    if (!h.smtp_host.trim()) l.host = "Chưa nhập máy chủ SMTP";
    if (!(h.smtp_port > 0 && h.smtp_port < 65536)) l.port = "Cổng phải từ 1 đến 65535";
    if (sender && !isEmail(sender)) l.sender = `Email không hợp lệ: ${sender}`;
    if (testing && !sender) l.sender = "Chưa nhập email gửi";
    if (testing && !password.trim() && !h.has_password) l.password = "Chưa nhập mật khẩu ứng dụng";
    if (testing && !h.recipients.length) l.recipients = "Chưa có email nhận";
    return l;
  };
  const error = validate(submitted === "mail");
  const hasError = Object.keys(error).length > 0 || recipientsInvalid;
  const errorFor = (k: string) => (submitted || touchedFields[k] ? error[k] : undefined);
  const blurProps = (k: string) => ({ onBlur: () => setTouchedFields((c) => ({ ...c, [k]: true })) });

  const save = async (action: Action) => {
    setSaveError("");
    setSubmitted(action);
    if (Object.keys(validate(action === "mail")).length || recipientsInvalid) return focusFirstInvalid();
    setBusy(BUSY_TEXT[action]);
    let saved = false;
    try {
      await call("save_settings", { h, password });
      saved = true;
      if (password.trim()) patch({ has_password: true });
      setPassword("");
      await p.onSaved();
      if (action === "mail") p.notify(`Đã gửi email thử tới ${await call<string>("send_test_mail")}`);
      else if (action === "windows") {
        await call("show_test_notification");
        p.notify("Đã hiện cửa sổ nhắc và toast thử. Nếu không thấy toast, kiểm tra chế độ Không làm phiền của Windows.");
      } else p.notify("Đã lưu cấu hình");
      setSubmitted("");
    } catch (e) {
      setSaveError(saved ? `Đã lưu cấu hình nhưng ${TEST_ERROR[action]}. ${e}` : `Không lưu được: ${e}`);
    }
    setBusy("");
  };

  return (
    <main className="settings-page">
      {isEmailIncomplete(p.settings) && (
        <div className="banner">Chưa cấu hình đủ email nên thông báo chỉ hiện trên máy này. Cách cài đặt với Gmail có trong trang Trợ giúp, mục Email.</div>
      )}
      <section>
        <h2>Email gửi thông báo</h2>
        <div className="form-grid two-cols">
          <Field label="Máy chủ SMTP" error={errorFor("host")}>
            <input value={h.smtp_host} onChange={(e) => patch({ smtp_host: e.target.value })} {...blurProps("host")} />
          </Field>
          <Field label="Cổng" error={errorFor("port")} hint="Gmail: smtp.gmail.com, cổng 587 hoặc 465">
            <input inputMode="numeric" value={h.smtp_port || ""} onChange={(e) => patch({ smtp_port: Number(e.target.value.replace(/\D/g, "")) })} {...blurProps("port")} />
          </Field>
          <Field label="Email gửi" error={errorFor("sender")}>
            <input placeholder="tenban@gmail.com" value={h.sender_email} onChange={(e) => patch({ sender_email: e.target.value })} {...blurProps("sender")} />
          </Field>
          <Field label="Tên người gửi">
            <input value={h.sender_name} onChange={(e) => patch({ sender_name: e.target.value })} />
          </Field>
          <Field
            fullWidth
            label="Mật khẩu ứng dụng"
            error={errorFor("password")}
            hint="Đây không phải mật khẩu đăng nhập Gmail. Bật Xác minh 2 bước cho tài khoản Google, rồi tạo tại myaccount.google.com/apppasswords."
          >
            <input
              type="password"
              autoComplete="off"
              placeholder={h.has_password ? "Đã lưu. Để trống nếu không đổi" : "16 ký tự do Google cấp"}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </Field>
        </div>
      </section>

      <section>
        <h2>Email nhận mặc định</h2>
        <EmailInput
          label="Mọi thông báo đều gửi tới các email này"
          error={errorFor("recipients")}
          value={h.recipients}
          onChange={(recipients) => patch({ recipients })}
          onInvalidChange={setRecipientsInvalid}
        />
      </section>

      <section>
        <h2>Ứng dụng</h2>
        <label className="checkbox-row">
          <input type="checkbox" checked={h.start_with_windows} onChange={(e) => patch({ start_with_windows: e.target.checked })} />
          Tự khởi chạy cùng Windows (chạy ẩn dưới khay hệ thống)
        </label>
        <div className="field">
          <label className="checkbox-row">
            <input type="checkbox" checked={h.auto_relaunch} onChange={(e) => patch({ auto_relaunch: e.target.checked })} />
            Tự mở lại ứng dụng nếu bị tắt
          </label>
          <small className="indent">
            Task Scheduler của Windows kiểm tra mỗi 15 phút. Nếu ứng dụng đang tắt, kể cả khi bạn chọn Thoát, nó sẽ được
            mở lại và chạy ẩn dưới khay hệ thống để không bỏ sót lịch nhắc. Bỏ chọn nếu muốn tắt hẳn ứng dụng.
          </small>
        </div>
        <label className="field narrow">
          <span>Định dạng ngày</span>
          <select value={h.date_format} onChange={(e) => patch({ date_format: e.target.value as Settings["date_format"] })}>
            <option value="dmy">Ngày/tháng/năm, ví dụ {formatDate("2027-01-20", "dmy")}</option>
            <option value="ymd">Năm-tháng-ngày, ví dụ {formatDate("2027-01-20", "ymd")}</option>
            <option value="mdy">Tháng/ngày/năm, ví dụ {formatDate("2027-01-20", "mdy")}</option>
          </select>
        </label>
      </section>

      <div className="row">
        <FormError error={submitted && hasError ? FORM_ERROR : saveError} />
        <button className="primary" disabled={!!busy} onClick={() => save("save")}>Lưu cấu hình</button>
        <button disabled={!!busy} onClick={() => save("mail")}>Lưu và gửi email thử</button>
        <button disabled={!!busy} onClick={() => save("windows")}>Lưu và thông báo thử trên Windows</button>
        <small role="status">{busy}</small>
      </div>
    </main>
  );
}
