// Chép bộ cài vừa build ra thư mục bo-cai với tên không dấu kèm số phiên bản.
import fs from "node:fs";

const { productName, version } = JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8"));
const nguon = `src-tauri/target/release/bundle/nsis/${productName}_${version}_x64-setup.exe`;
const dich = `bo-cai/CaiDat-Soda-SoTheoDoiThuBaoLanh-${version}.exe`;
fs.mkdirSync("bo-cai", { recursive: true });
fs.copyFileSync(nguon, dich);
console.log(`Bộ cài: ${dich}`);
