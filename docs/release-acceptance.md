# Release acceptance — do not publish prematurely

This document is the release checklist, not a statement of completed acceptance. Do not mark an item passed without reproducible evidence for the exact release commit and artifacts.

## Required gates

- **Identity and licensing:** product and operational release URLs point to NabzScope. Preserve upstream attribution, MIT license, dependency/asset notices, persisted data formats and a verified migration/rollback path. No credentials or real machine records in the public repository.
- **Localization:** all fourteen desktop and phone languages, including all user-visible controls, errors, confirmations, guidance, accessibility names and contextual help. Preserve technical symbols, raw OS diagnostics and data values. Verify placeholders, no unintended fallback, RTL layout, units and glyphs; review natural translation quality. Test 17 pages, short and long labels, small windows, high text size, keyboard and touch access. A translation table alone does not establish coverage.
- **Measurement integrity:** reproduce original defect, prove minimal correction, include malformed/missing samples, resets, idle zero, partial aggregates, virtual versus physical scope, observed bind scope versus reachability, and replay/stale state. Do not alter the scoring workloads without separately versioning methodology.
- **Compatibility and resource use:** native Fedora/COSMIC light/dark behavior; all 13 interface themes and 17 popout skins, all 14 screensavers and optional COSMIC panel, full GUI regression, no new permanent services enabled by default. Record controlled baseline versus candidate startup, idle RAM, CPU, and temperature before claiming a performance improvement.
- **Package and rollback:** build from locked source using a reviewed workflow or supported native tooling. Verify SHA-256, license notices, RPM metadata and signature status, executable/dependency checks, desktop launcher and identity. Test installation and uninstall/return to previous version on a disposable environment. Do not instruct users to skip signature checks.
- **Release:** document version, changes, known limitations, source commit, package, SHA-256 checksums, and installation/rollback guide. The user must be able to identify exactly what was tested. No automatic installation; check only the independent project's release endpoint.

## Verification status

A historical candidate passed the existing automated test suite and a separate mobile localization browser test. Since then additional desktop/guide/identity/compatibility patches have been staged. These results cannot be presented as complete acceptance of the later source. Until the complete checklist passes, this is a development candidate, not an official release.

## فارسی

پذیرش نهایی فقط پس از تکمیل تمام رابط، کنترل‌ها، خطاها و راهنماهای چهارده زبان، نمایش درست در هر اندازه، بررسی هویت و مجوز، آزمون دقیق اندازه‌گیری و مصرف منابع، اعتبارسنجی بستهٔ نصب و بازگشت مطمئن انجام می‌شود. هیچ ادعای سرعت یا کاهش حافظه بدون اندازه‌گیری مقایسه‌ای معتبر نیست. داده‌های خصوصی، کلیدها و گزارش واقعی دستگاه وارد مخزن عمومی نمی‌شوند. نسخهٔ نهایی باید از مخزن اختصاصی مهدی‌آرتس و پس از موفقیت همهٔ مراحل منتشر شود.
