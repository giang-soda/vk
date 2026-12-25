// Copies the installer just built to bo-cai under an accent-free name with the version number.
import fs from "node:fs";

const { productName, version } = JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8"));
const source = `src-tauri/target/release/bundle/nsis/${productName}_${version}_x64-setup.exe`;
const target = `bo-cai/CaiDat-Soda-SoTheoDoiThuBaoLanh-${version}.exe`;
fs.mkdirSync("bo-cai", { recursive: true });
fs.copyFileSync(source, target);
console.log(`Bộ cài: ${target}`);
