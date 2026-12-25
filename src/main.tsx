import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { type BaoLanh, type CauHinh, DinhDangContext, goi } from "./api";
import { CuaSoNhac } from "./CuaSoNhac";
import { DanhSach } from "./DanhSach";
import { FormBaoLanh } from "./FormBaoLanh";
import { TrangCauHinh } from "./TrangCauHinh";
import { TrangDanhMuc } from "./TrangDanhMuc";
import { TrangTroGiup } from "./TrangTroGiup";
import "./styles.css";

function App() {
  const [trang, setTrang] = useState<"ds" | "xoa" | "dm" | "ch" | "tg">("ds");
  const [cauHinh, setCauHinh] = useState<CauHinh | null>(null);
  const [tin, setTin] = useState<{ s: string; loi: boolean; file?: string } | null>(null);
  /** Có `file` thì thông báo kèm nút mở thư mục chứa file đó. */
  const bao = useCallback((s: string, loi = false, file?: string) => setTin({ s, loi, file }), []);
  const tai = useCallback(() => goi<CauHinh>("doc_cau_hinh").then(setCauHinh, (e) => bao(String(e), true)), [bao]);

  useEffect(() => {
    tai();
  }, [tai]);
  useEffect(() => {
    if (!tin) return;
    const h = setTimeout(() => setTin(null), tin.loi || tin.file ? 10000 : 5000);
    return () => clearTimeout(h);
  }, [tin]);

  // Bấm vào toast hoặc "Xem chi tiết" ở cửa sổ nhắc thì mở chi tiết bản ghi đó.
  const [chiTiet, setChiTiet] = useState<BaoLanh | null>(null);
  useEffect(() => {
    const mo = async () => {
      try {
        const id = await goi<number | null>("lay_can_mo");
        if (id === null) return;
        const tim = (daxoa: boolean) => goi<BaoLanh[]>("theo_ids", { ids: [id], daxoa });
        // Thư đã xóa thì form tự chuyển sang chỉ xem.
        const b = (await tim(false))[0] ?? (await tim(true))[0];
        if (b) setChiTiet(b);
        else bao("Thư bảo lãnh trong thông báo này đã bị xóa vĩnh viễn.", true);
      } catch (e) {
        bao(String(e), true);
      }
    };
    const bo = listen("mo-ban-ghi", mo);
    bo.then(mo);
    return () => {
      bo.then((f) => f());
    };
  }, [bao]);

  const moTrang = (t: typeof trang) => {
    if (t === "ch") tai();
    setTin(null);
    setTrang(t);
  };

  return (
    <DinhDangContext value={cauHinh?.dinh_dang_ngay ?? "dmy"}>
      <header className="dau">
        <h1>Soda - Sổ theo dõi thư bảo lãnh</h1>
        <nav>
          <button aria-current={trang === "ds" ? "page" : undefined} onClick={() => moTrang("ds")}>Danh sách</button>
          <button aria-current={trang === "xoa" ? "page" : undefined} onClick={() => moTrang("xoa")}>
            <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden>
              <path d="M1.5 3.5h11M5 3.5V2h4v1.5M3 3.5l.6 8.5h6.8L11 3.5M5.7 6v3.5M8.3 6v3.5" />
            </svg>
            Đã xóa
          </button>
          <button aria-current={trang === "dm" ? "page" : undefined} onClick={() => moTrang("dm")}>Danh mục</button>
          <button aria-current={trang === "ch" ? "page" : undefined} onClick={() => moTrang("ch")}>Cấu hình</button>
          <button aria-current={trang === "tg" ? "page" : undefined} onClick={() => moTrang("tg")}>Trợ giúp</button>
        </nav>
      </header>
      {trang === "xoa" && <DanhSach key="xoa" daXoa cauHinh={cauHinh} bao={bao} />}
      {trang === "ds" && <DanhSach key="ds" cauHinh={cauHinh} bao={bao} />}
      {trang === "dm" && <TrangDanhMuc bao={bao} />}
      {trang === "tg" && <TrangTroGiup />}
      {trang === "ch" && cauHinh && <TrangCauHinh cauHinh={cauHinh} onLuu={tai} bao={bao} />}
      {chiTiet && (
        <FormBaoLanh key={chiTiet.id} banDau={chiTiet} emailMacDinh={cauHinh?.email_nhan ?? []} bao={bao} onDong={() => setChiTiet(null)} />
      )}
      {tin && (
        <div className={tin.loi ? "tin do" : "tin"} role={tin.loi ? "alert" : "status"}>
          <span>{tin.s}</span>
          {tin.file && (
            <button className="mo" onClick={() => goi("mo_thu_muc", { path: tin.file }).then(() => setTin(null), (e) => bao(String(e), true))}>
              Mở thư mục
            </button>
          )}
          <button aria-label="Đóng thông báo" onClick={() => setTin(null)}>×</button>
        </div>
      )}
    </DinhDangContext>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>{getCurrentWindow().label === "nhac" ? <CuaSoNhac /> : <App />}</StrictMode>,
);
