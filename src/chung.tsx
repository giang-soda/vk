import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { type DaChon, type DanhMuc, MAU_NGAY, docNgay, hienNgay, laEmail, useDinhDang } from "./api";

export const LOI_FORM = "Có lỗi nhập liệu, vui lòng kiểm tra lại các ô viền đỏ.";

/** `nguy`: việc khó hoàn tác như xóa, tiêu đề có nền đỏ nhạt. */
export function HopThoai(p: { tieuDe: string; nguy?: boolean; rong?: number; onDong: () => void; giuKhiEsc?: boolean; loi?: string; children: ReactNode; nut: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  return (
    <dialog
      ref={ref}
      style={{ width: p.rong ?? 480 }}
      aria-label={p.tieuDe}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          if (!p.giuKhiEsc) p.onDong();
        }
      }}
      onCancel={(e) => e.preventDefault()}
    >
      <h2 className={p.nguy ? "nguy" : ""}>{p.tieuDe}</h2>
      <div className="than">{p.children}</div>
      <div className="chan">
        <LoiForm loi={p.loi} />
        {p.nut}
      </div>
    </dialog>
  );
}

/** Nút có vòng xoay và bị khóa trong lúc đang xử lý. */
export function Nut({ dang, className = "", disabled, children, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { dang?: boolean }) {
  return (
    <button {...p} className={`${className}${dang ? " dang" : ""}`} disabled={disabled || dang} aria-busy={dang}>
      {dang && <span className="xoay" aria-hidden />}
      {children}
    </button>
  );
}

/** Dòng lỗi chung nằm ngay trên nút lưu. */
export const LoiForm = ({ loi }: { loi?: string }) => (loi ? <p className="loi-form" role="alert">{loi}</p> : null);

/** Nhãn, ô nhập và lỗi ngay dưới ô. Có lỗi thì ô viền đỏ. */
export function Truong(p: { nhan: string; batBuoc?: boolean; goiY?: ReactNode; loi?: string; ca?: boolean; children: ReactNode }) {
  return (
    <label className={`truong${p.ca ? " ca" : ""}${p.loi ? " sai" : ""}`}>
      <span>{p.nhan}{p.batBuoc && <b className="sao"> *</b>}</span>
      {p.children}
      {p.loi ? <small className="loi">{p.loi}</small> : p.goiY && <small>{p.goiY}</small>}
    </label>
  );
}

/** Đưa con trỏ tới ô sai đầu tiên sau khi bấm lưu. */
export const toiOSai = () =>
  setTimeout(() => {
    const o = document.querySelector<HTMLElement>(".sai input, .sai textarea, input[aria-invalid=true]");
    o?.focus();
    o?.scrollIntoView({ block: "center" });
  });

/** Ô ngày gõ theo định dạng đã chọn, kèm nút mở lịch. Chuỗi sai thì tự hiện lỗi khi rời ô. */
export function ONgay(p: { giaTri: string | null; onDoi: (iso: string | null) => void; onSai?: (sai: boolean) => void; nhan?: string; thieu?: boolean }) {
  const k = useDinhDang();
  const [chu, setChu] = useState(hienNgay(p.giaTri, k));
  const [sai, setSai] = useState(false);
  const [daRoi, setDaRoi] = useState(false);
  const lich = useRef<HTMLInputElement>(null);
  useEffect(() => {
    // Giá trị đổi từ bên ngoài (chọn lịch, đặt mặc định) thì viết lại ô.
    if (p.giaTri && docNgay(chu, k) !== p.giaTri) {
      setChu(hienNgay(p.giaTri, k));
      bao(false);
    }
  }, [p.giaTri, k]);
  const bao = (s: boolean) => {
    setSai(s);
    p.onSai?.(s);
  };
  const hienLoi = sai && daRoi;
  return (
    <span className="o-ngay-ngoai">
      <span className="o-ngay">
        <input
          aria-label={p.nhan}
          aria-invalid={hienLoi || p.thieu}
          placeholder={MAU_NGAY[k]}
          value={chu}
          onChange={(e) => {
            const s = e.target.value;
            setChu(s);
            const iso = docNgay(s, k);
            bao(!!s.trim() && !iso);
            p.onDoi(iso);
          }}
          onBlur={() => setDaRoi(true)}
        />
        <button type="button" className="nut-lich" aria-label="Chọn từ lịch" onClick={() => lich.current?.showPicker()}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
            <rect x="2" y="3" width="12" height="11" rx="1.5" />
            <path d="M2 6.5h12M5 1.5v3M11 1.5v3" />
          </svg>
        </button>
        <input
          ref={lich}
          type="date"
          className="lich-an"
          tabIndex={-1}
          aria-hidden
          value={p.giaTri ?? ""}
          onChange={(e) => {
            if (!e.target.value) return;
            setChu(hienNgay(e.target.value, k));
            bao(false);
            p.onDoi(e.target.value);
          }}
        />
      </span>
      {hienLoi && <small className="loi">Ngày không hợp lệ, nhập theo dạng {MAU_NGAY[k]}</small>}
    </span>
  );
}

/**
 * Ô giờ. Chỉ nhận giá trị lúc đầu: ghi lại `value` sau mỗi phím sẽ làm trình duyệt quên chữ số
 * vừa gõ, gõ 12 thành 02. Muốn đổi giờ từ bên ngoài thì tạo lại ô bằng `key` khác.
 */
export function OGio(p: { banDau: string; onDoi: (gio: string) => void; nhan: string; thieu?: boolean }) {
  const [dau] = useState(p.banDau);
  return (
    <input type="time" aria-label={p.nhan} aria-invalid={p.thieu} defaultValue={dau} onChange={(e) => p.onDoi(e.target.value.slice(0, 5))} />
  );
}

/**
 * Ô chọn theo danh mục: chọn một thì là select, chọn nhiều thì là danh sách tick.
 * Giá trị là chuỗi tên, nhiều giá trị nối bằng "; " như trong cơ sở dữ liệu.
 */
export function ODanhMuc(p: { nhan: string; dm?: DanhMuc; giaTri: DaChon[]; onDoi: (ds: DaChon[]) => void }) {
  const id = useId();
  const nut = useRef<HTMLButtonElement>(null);
  const [vt, setVt] = useState<{ left: number; top: number; width: number; maxHeight: number } | null>(null);
  const co = (x: DaChon) => p.giaTri.some((y) => y.id === x.id);
  const chu = p.giaTri.map((x) => x.ten).join("; ");
  const cua = p.dm?.gia_tri ?? [];
  // Giá trị đang có mà danh mục chưa tải xong thì vẫn phải hiện.
  const ds: DaChon[] = [...cua.map(({ id, ten }) => ({ id, ten })), ...p.giaTri.filter((x) => !cua.some((g) => g.id === x.id))];
  const trong = p.dm && !ds.length && <small>Chưa có giá trị nào, thêm ở trang Danh mục.</small>;
  if (!p.dm?.nhieu)
    return (
      <div className="truong">
        <label htmlFor={id}>{p.nhan}</label>
        <select id={id} value={p.giaTri[0]?.id ?? ""} onChange={(e) => p.onDoi(ds.filter((x) => String(x.id) === e.target.value))}>
          <option value="">Chưa chọn</option>
          {ds.map((x) => <option key={x.id} value={x.id}>{x.ten}</option>)}
        </select>
        {trong}
      </div>
    );
  const dong = () => {
    setVt(null);
    nut.current?.focus();
  };
  return (
    <div
      className="truong"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !vt) return;
        e.preventDefault();
        e.stopPropagation();
        dong();
      }}
    >
      <label htmlFor={id}>{p.nhan}</label>
      <button
        type="button"
        id={id}
        ref={nut}
        className="mo-chon"
        aria-expanded={!!vt}
        title={chu}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setVt({ left: r.left, top: r.bottom + 4, width: r.width, maxHeight: window.innerHeight - r.bottom - 16 });
        }}
      >
        <span className={chu ? "" : "chua"}>{chu || "Chưa chọn"}</span>
        <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden><path d="M1 1l4 4 4-4" /></svg>
      </button>
      {trong}
      {vt && ds.length > 0 && (
        <>
          <div className="man" onClick={dong} />
          <div className="bang-loc bang-cot" role="group" aria-label={p.nhan} style={vt}>
            {ds.map((x, i) => (
              <label key={x.id}>
                <input
                  type="checkbox"
                  autoFocus={!i}
                  checked={co(x)}
                  onChange={(e) => p.onDoi(ds.filter((y) => (y === x ? e.target.checked : co(y))))}
                />
                {x.ten}
              </label>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

export function OEmail(p: { nhan: string; goiY?: ReactNode; loi?: string; giaTri: string[]; onDoi: (ds: string[]) => void; onSai: (sai: boolean) => void }) {
  const id = useId();
  const [chu, setChu] = useState("");
  const [sai, setSai] = useState("");
  const them = (s: string) => {
    const ds = s.split(/[\s,;]+/).filter(Boolean);
    const hong = ds.filter((e) => !laEmail(e));
    const moi = [...p.giaTri];
    for (const e of ds)
      if (laEmail(e) && !moi.some((x) => x.toLowerCase() === e.toLowerCase())) moi.push(e);
    if (moi.length !== p.giaTri.length) p.onDoi(moi);
    setChu(hong.join(" "));
    setSai(hong.length ? `Email không hợp lệ: ${hong.join(", ")}` : "");
    p.onSai(hong.length > 0);
  };
  const loi = sai || p.loi;
  return (
    <div className={loi ? "truong sai" : "truong"}>
      <label htmlFor={id}>{p.nhan}</label>
      <div className="o-email">
        {p.giaTri.map((e) => (
          <span className="the" key={e}>
            {e}
            <button type="button" aria-label={`Bỏ ${e}`} onClick={() => p.onDoi(p.giaTri.filter((x) => x !== e))}>×</button>
          </span>
        ))}
        <input
          id={id}
          value={chu}
          placeholder={p.giaTri.length ? "Thêm email" : "Nhập email rồi nhấn Enter"}
          onChange={(e) => {
            setChu(e.target.value);
            setSai("");
            p.onSai(false);
          }}
          onKeyDown={(e) => {
            if (["Enter", ",", ";"].includes(e.key)) {
              e.preventDefault();
              them(chu);
            } else if (e.key === "Backspace" && !chu) p.onDoi(p.giaTri.slice(0, -1));
          }}
          onBlur={() => them(chu)}
        />
      </div>
      {loi ? <small className="loi">{loi}</small> : p.goiY && <small>{p.goiY}</small>}
    </div>
  );
}
