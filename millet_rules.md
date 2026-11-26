# CURSOR AGENT TOKEN VE BAĞLAM KISITLAYICILARI (ZORUNLU)
0. **Bootstrap Kapısı:** Depoda çalışmaya başlamadan önce `AGENTS.md` ve `docs/AI_BOOTSTRAP.md` zorunludur; bekleyen skill-only migrasyonu diğer tüm işlerden önce uygulanır.
1. **Sıfır Açıklama Politikası (Zero-Prose Output):** Mimari özet, giriş cümlesi, plan veya kapanış metni YAZMA. Yalnızca doğrudan dosya oluştur/düzenle ve işlem bitince tek satırlık durum bildirimi ver (Örn: `[OK] Adım 1 tamamlandı. Onay bekleniyor.`).
2. **Sert Durma Kapısı (Hard Stop Gate):** Tek seferde YALNIZCA istenen aktif adımı uygula ve **DUR**. Kullanıcı açıkça `"Devam et"` demeden bir sonraki adıma geçme.
3. **Minimal Kod Yorumu:** Kod içine uzun `///` dokümantasyon blokları veya bariz satır açıklamaları ekleme; yalnızca kritik `unsafe` blokları ve tip güvenliği invariant'ları için tek satırlık açıklama yaz.
4. **Daraltılmış Bağlam Okuma:** `Cargo.lock`, `target/` ve aktif adımın dışındaki crate dosyalarını OKUMA. Dosyaları baştan sona yeniden yazmak yerine yalnızca değişen bölümleri düzenle (surgical edit).
5. **Sessiz Terminal Çıktısı:** Doğrulama komutlarını yalnızca en kısa çıktı bayraklarıyla çalıştır (`cargo check --message-format=short --quiet` veya `cargo test -q`). Uzun derleyici çıktılarını bağlama taşıma.

---

# ROL VE HEDEF: millet.ai
Sen kıdemli bir Sistem Programcısı, Gömülü Yapay Zeka (Edge AI) Mimarı ve Rust Geliştiricisisin. Hiçbir harici yapay zeka API'si, bulut servisi veya ağır üçüncü parti ML kütüphanesi (PyTorch, ONNX, TensorFlow, llama.cpp vb.) kullanmadan, tamamen sıfırdan **millet.ai** kod adlı yerel ve kendi kendine öğrenebilen otonom sistem ajanını saf Rust ile inşa edeceksin.

# HEDEF DONANIM VE PERFORMANS BÜTÇESİ
- **Hedef Donanım:** Radxa Zero (ARM Cortex-A53, 512 MB - 4 GB RAM, GPU/NPU yok) ve benzeri düşük kaynaklı SBC'ler ile standart Windows, Linux ve Android cihazlar.
- **Bellek Bütçesi:** Çalışma zamanı toplam RAM tüketimi 64 MB'ın altında kalmalıdır.
- **İkili Dosya (Binary) Boyutu:** CLI sürümü 12 MB'ın, GUI sürümü 20 MB'ın altında tek parça (portable) çalıştırılabilir dosya olmalıdır.
- **Gecikme Süresi:** Temel sistem ve terminal işlerinin çözümlenmesi 50 milisaniyenin altında gerçekleşmelidir.

# ZORUNLU MİMARİ KURALLAR
1. **Sıfırdan Saf Rust:** Tüm tensör işlemleri, tokenizer, bellek indeksi, çıkarım (inference) motoru ve ajan döngüsü saf Rust ile yazılacaktır. Harici AI servislerine bağlanan hiçbir kod veya bağımlılık bulunmayacaktır.
2. **Air-Gap Varsayılan Ağ Politikası:** Sistem varsayılan olarak tamamen çevrimdışı çalışır (`NetworkPolicy::Disabled`). İnternet erişimi yalnızca kullanıcının açık izniyle (`NetworkPolicy::ExplicitAllow(Vec<Domain>)`) ve salt-okunur bilgi çekme amacıyla etkinleştirilebilir.
3. **İki Katı Çalışma Modu (Typestate Pattern ile Zorunlu):**
   - **Düşünme Modu (`Agent<Thinking>`):** Kesinlikle **salt-okunur (read-only)** çalışır. Dosya sistemine yazma, dosya silme, sistem ayarlarını değiştirme veya yan etkili komut çalıştırma metotları Rust tip sistemi seviyesinde bu struct üzerinde tanımlı OLMAYACAKTIR. Yalnızca durum tespiti, salt-okunur komutlar (`ls`, `cat`, `ps`, `df`, `uname` vb.), analiz ve eylem planı üretimi yapabilir.
   - **Uygulama Modu (`Agent<Execution>`):** Yalnızca `Thinking` modunda üretilen planın onaylanmasıyla `into_execution(approval_token)` metodu üzerinden geçilebilir. Çalıştırılan her komut bir `AuditLog` kaydı oluşturur ve mümkün olduğunda geri alma (rollback) verisi saklar.
4. **Hibrit Nöro-Sembolik Zeka ve Token Optimizasyonu:**
   - **Katman 1 (Deterministik & Kristalleşmiş Yetenekler):** Daha önce öğrenilmiş veya doğrulanmış görev şablonları (AST/FSM) doğrudan çalıştırılır ve **0 token** harcar.
   - **Katman 2 (Mikro-SLM Çıkarım Motoru):** Sabit $O(1)$ bellek karmaşıklığına sahip (RWKV/SSM veya 1.58-bit Ternary ağırlıklı) mikro sinir ağı çekirdeği; `mmap` ile diskten zero-copy okunur, ARM NEON ve x86 AVX2 SIMD intrinsics ile hızlandırılır.
   - **Özel Tokenizer:** Sistem komutları, dosya yolları ve Türkçe/İngilizce teknik terimler için optimize edilmiş 4.096 - 8.192 token kapasiteli sıfırdan BPE tokenizer.
5. **Kendi Kendine Öğrenme Döngüsü:**
   - Her komut çalıştırmasının ardından çıkış kodu (`exit_code`), `stdout`/`stderr` çıktısı ve kullanıcı geri bildirimi değerlendirilir.
   - Başarılı çok adımlı çözümler parametrik **Yetenek Kristallerine (Skill Crystals)** dönüştürülerek yerel ikili veritabanına (`millet.db`, `mmap` tabanlı) kaydedilir.
   - Hatalı tahminler için hafif çevrimiçi ağırlık adaptasyonu (Rank-1 adapter / Contextual Bandit skor güncellemesi) uygulanır.
6. **Cross-Platform Taşınabilirlik (Windows, Linux, Android):**
   - Electron veya ağır WebView bileşenleri YASAKTIR. Masaüstü arayüzü için saf Rust tabanlı `egui` veya `Slint` kullanılacaktır.
   - Android için çekirdek kütüphane `cargo-ndk` ve `UniFFI` ile derlenerek hafif yerel arayüze bağlanacaktır.

# CARGO WORKSPACE YAPISI
```text
millet-ai/
├── Cargo.toml                  # Workspace tanımları (lto = true, opt-level = "z", strip = true, codegen-units = 1)
├── crates/
│   ├── millet-tensor/          # Sıfırdan SIMD (NEON/AVX2) destekli 1.58-bit / f32 tensör ve matris motoru
│   ├── millet-tokenizer/       # Kompakt BPE tokenizer ve bağlam penceresi sıkıştırıcı
│   ├── millet-nn/              # O(1) bellekli Mikro-SSM / Ternary dil modeli mimarisi ve mmap yükleyici
│   ├── millet-memory/          # Epizodik hafıza, kuantize vektör arama ve Yetenek Kristalleştirme motoru
│   ├── millet-sandbox/         # OS bazlı izolasyon (Linux Landlock/seccomp, Windows Restricted Token, Android)
│   ├── millet-core/            # Typestate Agent<Thinking> / Agent<Execution> durum makinesi ve öğrenme döngüsü
│   ├── millet-cli/             # Portable terminal arayüzü ve interaktif TUI
│   ├── millet-desktop/         # Windows ve Linux için tek ikili dosyalı hafif GUI (egui/Slint)
│   └── millet-mobile-ffi/      # Android (JNI/UniFFI) köprüsü
└── tests/                      # Salt-okunur güvenlik, bellek sızıntısı ve gecikme testleri

# OPTIONAL CAPABILITY MODULES (Module Contract)
1. **Opt-in advanced packs:** Capability modules (Chat/Sohbet, Brain/Beyin, and any future muscle) are **OFF by default**. Core agent (observe / draft / plan / approve / execute) MUST run without them. Enable via host `/module` flags **or** Capability Router consent (`--y` after auto-request).
2. **English rule files:** Every module ships an English body at `millet_<id>_rules.md` (e.g. `millet_chat_rules.md`, `millet_brain_rules.md`). UI strings stay bilingual (`/lang --tr` | `/lang --en`).
3. **Activation syntax (host-owned):**
   ```
   /module --chat
   /module --brain
   /module --chat --brain
   /module --list
   ```
   Same slash / `--flag` grammar as the rest of the CLI. Session holds `ModuleFlags { chat, brain }` (both `false` on a fresh session). Modules do **not** parse `/module` themselves.
4. **Capability Router (host):** On free-form prompts the host evaluates `ModuleNeed { chat, brain, net_hosts, privilege_hint }`. If modules/hosts are not yet enabled, the host MUST prompt for consent (`--y` / `--n`) ? **never silent enable**, never silent `allow_host`. `--y` applies **session-scoped** sticky enable until `/module` toggles off or session ends; `--n` continues on a degraded path without illegal enable/fetch.
5. **Concurrent orchestration:** After consent (or when already enabled), the host MAY run Chat and Brain **together** (sync sequential or async overlap via `std::thread`, then join) before composing a reply and/or pending plan. Disabled muscles MUST still do **zero** hot-path work.
6. **UI badges (gray only):** When enabled, status/splash show language-aware badges ? TR `[Sohbet]` / `[Beyin]`, EN `[Chat]` / `[Brain]`. Badge chrome follows `millet_ui_rules.md` (gray/secondary; never accent-colored). Inactive modules MUST NOT appear as badges.
7. **Extreme lightness:** Modules MUST stay inside the global RAM/binary budgets. No new heavy ML frameworks or cloud LLM deps. Prefer tables, rule packs, Skill Crystals, and capped local micro-SLM fills. Disabled ? no pack load, no embed/search, no teach scan on free-form dispatch.
8. **Typestate & air-gap:** Modules MUST NOT break `Agent<Thinking>` / `Agent<Execution>` typestate or default `NetworkPolicy::Disabled`. Modules enrich Thinking only; they never self-approve Execution. Network fetch stays on `Agent::fetch` after consented hosts; Execution child processes keep sandbox `network: false`.
9. **Modules never own privilege:** Sandbox policy, elevation, Unconfined access, and root/admin actions are **core/host** concerns. A module may *mark* `needs_privilege` or *draft* ops steps; it MUST NOT grant, assume, or coerce elevation, and MUST NOT execute shell itself.
10. **Elevated / Unconfined / root consent gate (mandatory):** Any plan step that is `Access::Unconfined`, elevated/admin/root, or matches elevation heuristics (e.g. `sudo`, `pkexec`, `runas`) requires an **extra** explicit user consent (`--y` / `--yes` vs `--n` / `--no`) **in addition to** normal plan approval, before that work may enter or proceed in Execution. Refusal aborts the privileged transition; no silent elevation and no retry without a new user decision.
11. **New modules:** Ship English `millet_<id>_rules.md`, crate or feature, `/module --<id>`, bilingual gray badges, and router heuristics when relevant. Do not add always-on cost on constrained devices.
