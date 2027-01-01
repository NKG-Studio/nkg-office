# NKG Office 桌面版

用 Rust 开发的本地办公软件。通过 eframe、egui、wgpu 和 [NKG UI 原生组件](https://github.com/NKG-Studio/nkg-ui/tree/d231e22c230d240ceed5e07545455677233891aa/native) 绘制窗口。无需浏览器、WebView、Node.js、Microsoft Office 或额外的 PDF 动态库。

## Windows 使用

解压便携包后运行 `nkg-office.exe`。可一次拖入多个文件、用 Ctrl + O 多选打开，或从命令行传入多个路径。建议使用支持 DirectX 12 或 Vulkan 的 Windows x64 设备。

```powershell
.\nkg-office.exe "D:\文档\项目计划.xlsx" "D:\文档\预算.xlsx"
```

- 窗口使用自绘顶栏，拖动空白区域移动窗口，双击切换最大化，也可以从边角调整大小。
- Ctrl + O 打开，Ctrl + S 保存，Ctrl + Shift + S 另存为。首次保存导入文档时会建议副本文件名。
- 每份文件有独立标签页。用 Ctrl + Tab 或 Ctrl + Shift + Tab 切换，Ctrl + W 关闭当前标签。重复打开同一路径会切回原标签，保留未保存的内容。
- Ctrl + Z 撤销，Ctrl + Y 重做。每份文档独立保留最多 40 组编辑历史。关闭有改动的文档或退出时会提示。最近文件列表仅在本次运行中保留。
- 文件写入同目录临时文件，完成后再替换目标。桌面版不读取之前网页保存在 IndexedDB 的草稿，请从旧版导出后打开。

## 搜索与并排预览

- 在编辑器中点「搜索」或按 Ctrl + F，输入内容后自动定位第一项。Enter / Shift + Enter 在搜索框内前后跳转，也可用 F3 / Shift + F3。Esc 关闭搜索。每个标签独立保留搜索词。
- 搜索不区分大小写。表格查找当前工作簿所有工作表中的单元格内容、公式和显示值，按工作表、行、列顺序高亮定位。Word 按段落、PPT 按文本对象、PDF 按页面定位。PDF 仅搜索可提取文字，不含扫描图片识别。
- 打开至少两份表格，点击标签栏的「并排」，或右键另一份表格的标签并选「在右侧预览」。左侧用于编辑和搜索，右侧只读，可独立滚动和切换工作表。点「交换」切换编辑对象，点右栏的 × 退出并排并保留两份文档。

## 格式范围

| 文件 | 当前支持 | 兼容性限制 |
| --- | --- | --- |
| 表格 | 新增与切换工作表、单元格编辑、加粗、填色、多行粘贴、键盘移动、同表四则运算及 SUM、AVERAGE、MIN、MAX、COUNT | 部分公式回退到导入时的缓存。合并、隐藏状态、复杂样式和图表可能丢失 |
| PPTX | 新增、复制、移动和删除幻灯片，编辑文本、图片、背景和字号，放映时方向键切页，Esc 退出 | 按 16∶9 重建。母版、动画、组合对象和备注等可能丢失 |
| PDF | 阅读、缩放、旋转、增删和调序、合并、提取单页、手写批注 | 导出后笔迹固定到页面。不能编辑原文字或打开加密文件。重组页面可能丢失书签、表单和签名 |
| DOCX | 正文、标题、加粗、斜体、下划线、对齐、列表和图片 | 按段落编辑并重建，不保留段内混合样式、复杂表格、页眉页脚和精确分页 |

表格双击或按 F2 编辑公式栏。幻灯片单击对象后在上方编辑文字，拖动对象移动，拖右下角缩放。Word 用「＋ 段落」创建独立段落，回车在段内换行。支持 PNG 和 JPEG 图片。

请保留原始文件。当前实现适合基础文档，不保证复杂文件无损往返。打开文件上限为 256 MiB，OOXML 解压总量上限也为 256 MiB。大文件解析和 PDF 栅格化在本机执行，可能暂时阻塞界面。

### 表格导入和保存

- 可读写工作簿 XLSX、XLS、ODS、XLTX。可额外导入 XLSB、XLSM、XLT、XLTM、OTS、FODS 和 Excel 2003 XML。ET、ETT 仅支持内部采用兼容 Excel 格式的文件。宏不会运行或保留。
- 可导入 CSV、TSV、TXT、PSV、HTM、HTML。分隔文本支持 UTF-8、带 BOM 的 UTF-16 和 GBK / GB18030。导出 CSV、TSV、TXT、PSV、HTML 只写当前工作表的值。需要保留多张表、公式或样式时，请另存工作簿。
- 单元格可以选择常规、数值、千分位、百分比、人民币、日期、时间、日期时间和科学计数。不同文件格式的样式支持范围有差异。

## 构建与测试

安装 rustup、Windows MSVC C++ 构建工具及 Windows SDK，仓库通过 `rust-toolchain.toml` 固定 Rust 1.97.1。

```powershell
cargo test --locked
cargo build --locked --release
.\scripts\package.ps1
```

可执行文件在 `target/release/nkg-office.exe`，打包脚本生成便携目录、ZIP 和 SHA-256 校验文件。测试使用内存中的 egui 上下文，不打开系统窗口。额外运行 `cargo test --locked samples -- --ignored` 可在 `target/samples/` 生成四种格式的样本。

## 代码与资源

- `vendor/nkg-ui/` 直接使用上面所列提交的原生库源码，`assets/nk.webp` 来自同一版本。应用使用 configure、enable_frost、backdrop、liquid、glass、primary、scroll、fade_scrollbars 和 slider。
- `assets/blank.pptx` 和 `assets/base.docx` 分别由 PptxGenJS 4.0.1 和 docx 9.23.0 生成，作为内嵌空白 OOXML 模板。运行时由 Rust 写入文档内容和媒体关系。
- `tests/fixtures/` 是使用 openpyxl、python-pptx、pypdf 和 python-docx 独立生成的导入测试样本。常规构建与测试不依赖 Python。
- `src/sheet.rs`、`src/slides.rs`、`src/pdf.rs`、`src/word.rs` 实现各自编辑器及文件读写。`src/package.rs` 和 `src/formula.rs` 负责 OOXML 部件和公式计算。
