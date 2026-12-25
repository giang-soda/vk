import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { type NhacDenHan, conBaoNhieu, congNgay, goi, hienSo, homNay, isoGio, ngayChu, tenDaChon, useTuTai } from "./api";

const sau = (phut: number) => isoGio(new Date(Date.now() + phut * 60000));
const HEN: [string, () => string][] = [
  ["10 phút", () => sau(10)],
  ["30 phút", () => sau(30)],
  ["1 giờ", () => sau(60)],
  ["3 giờ", () => sau(180)],
  ["09:00 sáng mai", () => `${congNgay(homNay(), 1)}T09:00`],
];

export function CuaSoNhac() {
  const [ds, setDs] = useState<NhacDenHan[]>([]);
  const [hen, setHen] = useState(1);
  const [loi, setLoi] = useState("");
  const tai = useCallback(() => {
    goi<NhacDenHan[]>("nhac_dang_hien").then(setDs, (e) => setLoi(String(e)));
  }, []);
  useTuTai(tai);

  const xem = (ids: number[]) => goi("da_xem", { ids }).catch((e) => setLoi(String(e)));
  const lai = (ids: number[]) => goi("nhac_lai", { ids, luc: HEN[hen][1]() }).catch((e) => setLoi(String(e)));
  const mo = (id: number) => goi("mo_chi_tiet", { id }).catch((e) => setLoi(String(e)));
  const tatCa = ds.map((n) => n.id);

  // Thư nằm dưới mép cửa sổ rất dễ bị sót, nên đếm để nhắc cuộn xuống.
  const khung = useRef<HTMLUListElement>(null);
  const [conDuoi, setConDuoi] = useState(0);
  const thuODuoi = () => {
    const day = khung.current!.getBoundingClientRect().bottom;
    return [...khung.current!.children].filter((li) => {
      const o = li.getBoundingClientRect();
      return (o.top + o.bottom) / 2 > day;
    });
  };
  const dem = () => setConDuoi(thuODuoi().length);
  useLayoutEffect(() => {
    dem();
    const theoDoi = new ResizeObserver(dem);
    theoDoi.observe(khung.current!);
    return () => theoDoi.disconnect();
  }, [ds]);

  return (
    <div className="nhac">
      <header>
        <h1>{ds.length > 1 ? <><b>{hienSo(ds.length)}</b> thư bảo lãnh cần chú ý</> : "Thư bảo lãnh cần chú ý"}</h1>
        <label>
          Nhắc lại sau{" "}
          <select value={hen} onChange={(e) => setHen(+e.target.value)}>
            {HEN.map(([t], i) => <option key={t} value={i}>{t}</option>)}
          </select>
        </label>
      </header>
      {loi && <p className="loi" role="alert">{loi}</p>}
      <div className="khung">
        <ul ref={khung} onScroll={dem}>
          {ds.map(({ id, con_ngay, bao_lanh: b }, i) => (
            <li key={id}>
              <strong className={con_ngay <= 0 ? "do" : ""}>
                {conBaoNhieu(con_ngay)}
                {ds.length > 1 && <small>Thư {hienSo(i + 1)}/{hienSo(ds.length)}</small>}
              </strong>
              <dl>
                {(
                  [
                    ["Ngày hết hạn", ngayChu(b.ngay_het_han)],
                    ["Khách hàng", b.khach_hang],
                    ["Dự án", b.du_an],
                    ["Số HĐ", b.so_hd],
                    ["Số thư bảo lãnh", b.so_thu],
                    ["Loại bảo lãnh", tenDaChon(b, "loai_bao_lanh")],
                    ["Ngân hàng", b.ngan_hang],
                    ["Giá trị", b.gia_tri ? hienSo(b.gia_tri) : ""],
                    ["Gia hạn", b.can_gia_han ? "Có phải gia hạn" : ""],
                    ["Ghi chú", b.ghi_chu],
                  ] as const
                ).filter(([, v]) => v).map(([t, v]) => <div key={t}><dt>{t}</dt><dd>{v}</dd></div>)}
              </dl>
              <div className="hang cuoi">
                {/* Thông báo thử dùng thư mẫu, không có gì để mở. */}
                <button disabled={!b.id} title={b.id ? "" : "Thông báo thử không có thư bảo lãnh để mở"} onClick={() => mo(b.id)}>Xem chi tiết</button>
                <button onClick={() => lai([id])}>Nhắc lại sau</button>
                <button className="chinh" onClick={() => xem([id])}>Đã xem</button>
              </div>
            </li>
          ))}
        </ul>
        {conDuoi > 0 && ds.length > 1 && (
          <button className="con-duoi" onClick={() => thuODuoi()[0]?.scrollIntoView({ behavior: "smooth" })}>
            ↓ Còn {hienSo(conDuoi)} thư ở dưới
          </button>
        )}
      </div>
      <footer>
        <small>Đóng cửa sổ này sẽ nhắc lại sau 30 phút.</small>
        {ds.length > 1 && (
          <>
            <button onClick={() => lai(tatCa)}>Nhắc lại tất cả</button>
            <button className="chinh" onClick={() => xem(tatCa)}>Đã xem tất cả</button>
          </>
        )}
      </footer>
    </div>
  );
}
