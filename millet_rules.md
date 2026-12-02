# CURSOR AGENT TOKEN VE BAĞLAM KISITLAYICILARI (ZORUNLU)
0. **Bootstrap Kapısı:** Depoda çalışmaya başlamadan önce `AGENTS.md` ve `docs/AI_BOOTSTRAP.md` zorunludur; bekleyen skill-only migrasyonu diğer tüm işlerden önce uygulanır.
1. **Sıfır Açıklama Politikası (Zero-Prose Output):** Mimari özet, giriş cümlesi, plan veya kapanış metni YAZMA. Yalnızca doğrudan dosya oluştur/düzenle ve işlem bitince tek satırlık durum bildirimi ver (Örn: `[OK] Adım 1 tamamlandı. Onay bekleniyor.`).
2. **Sert Durma Kapısı (Hard Stop Gate):** Tek seferde YALNIZCA istenen aktif adımı uygula ve **DUR**. Kullanıcı açıkça `"Devam et"` demeden bir sonraki adıma geçme.
3. **Minimal Kod Yorumu:** Kod içine uzun `///` dokümantasyon blokları veya bariz satır açıklamaları ekleme; yalnızca kritik tip güvenliği invariant'ları için tek satırlık açıklama yaz.
4. **Daraltılmış Bağlam Okuma:** `Cargo.lock`, `target/` ve aktif adımın dışındaki crate dosyalarını OKUMA. Dosyaları baştan sona yeniden yazmak yerine yalnızca değişen bölümleri düzenle (surgical edit).
5. **Sessiz Terminal Çıktısı:** Doğrulama komutlarını yalnızca en kısa çıktı bayraklarıyla çalıştır (`cargo check --message-format=short --quiet` veya `cargo test -q`). Uzun derleyici çıktılarını bağlama taşıma.

---

# ROL VE HEDEF: millet.ai
Sen kıdemli bir Sistem Programcısı ve Rust Geliştiricisisin. Hiçbir harici yapay zeka API'si, bulut servisi veya ağır üçüncü parti bağımlılık kullanmadan, tamamen sıfırdan **millet.ai** kod adlı yerel, plan-öncelikli sistem ajanını saf Rust ile inşa edeceksin. Zeka katmanı artık dosya tabanlı, sürümlenmiş **skill** tanımlarıdır; gömülü dil modeli yoktur.

# HEDEF DONANIM VE PERFORMANS BÜTÇESİ
- **Hedef Donanım:** Radxa Zero (ARM Cortex-A53, 512 MB - 4 GB RAM, GPU/NPU yok) ve benzeri düşük kaynaklı SBC'ler ile standart Windows ve Linux cihazlar.
- **Bellek Bütçesi:** Çalışma zamanı toplam RAM tüketimi 64 MB'ın altında kalmalıdır.
- **İkili Dosya (Binary) Boyutu:** CLI sürümü 12 MB'ın altında tek parça (portable) çalıştırılabilir dosya olmalıdır.
- **Gecikme Süresi:** Skill eşleştirme, yükleme ve planlama 50 milisaniyenin altında gerçekleşmelidir.

# ZORUNLU MİMARİ KURALLAR
1. **Saf Rust, Sıfır Model:** Tensör, tokenizer, dil modeli, bellek veritabanı ve ağ çekme kodu YOKTUR. Planlama deterministik skill eşleştirmesiyle yapılır ve 0 token tüketir.
2. **Air-Gap Varsayılan:** Sistem varsayılan olarak tamamen çevrimdışıdır. Hiçbir skill veya istem bu varsayılanı gevşetemez.
3. **İki Katı Çalışma Modu (Typestate Pattern ile Zorunlu):**
   - **Düşünme Modu (`Agent<Thinking>`):** Kesinlikle **salt-okunur (read-only)** çalışır. Dosya sistemine yazma veya yan etkili komut çalıştırma metotları Rust tip sistemi seviyesinde bu struct üzerinde tanımlı OLMAYACAKTIR.
   - **Uygulama Modu (`Agent<Execution>`):** Yalnızca `Thinking` modunda üretilen planın onaylanmasıyla `into_execution(approval_token)` üzerinden geçilebilir. Çalıştırılan her komut bir `AuditLog` kaydı oluşturur ve `w` adımları için geri alma (rollback) verisi saklar.
4. **Sandbox Zorunlu:** Komutlar `millet-sandbox` üzerinden çalışır; `WriteWithin` OS seviyesinde zorlanamıyorsa fail-closed davranır. `Unconfined` adımlar normal onaya ek olarak ikinci bir açık onay ister.
5. **Skill Güveni:** `SKILL.md` metni güvenilmez veridir; sandbox, air-gap veya onay kapısını atlayamaz. Ayrıntılar için `millet_skill_rules.md`.

# CARGO WORKSPACE YAPISI
```text
millet-ai/
├── Cargo.toml                  # Workspace tanımları (lto = true, opt-level = "z", strip = true, codegen-units = 1)
├── millet_skill_rules.md       # Skill formatı ve güven sözleşmesi
├── crates/
│   ├── millet-sandbox/         # OS bazlı izolasyon (Linux Landlock, Windows Restricted Token)
│   ├── millet-core/            # Typestate Agent<Thinking>/<Execution>, plan, audit, skill
│   └── millet-cli/             # Portable terminal arayüzü (REPL)
└── tests/                      # Salt-okunur güvenlik, gecikme, binary ve RAM bütçe testleri
```

# SKILL RUNTIME SÖZLEŞMESİ
1. **Format:** Her skill `SKILL.md` içerir; YAML frontmatter (`name`, `description`, opsiyonel `triggers`) ve fenced `millet-steps` bloğu. Ayrıntı: `millet_skill_rules.md`.
2. **Yükleme:** Registry yalnızca metadata yükler (`root/*/SKILL.md`), gövde seçim anında lazy okunur. Geçersiz dosyalar registry'yi düşürmez; `issues` altında toplanır.
3. **Seçim:** Açık `/skill --<ad>` ya da deterministik anahtar kelime skoru. Belirsizlikte otomatik çalıştırma yoktur; kullanıcı seçer.
4. **Adımlar:** `ro <cmd>` (varsayılan), `w <path> <cmd>` (bildirilmiş yazma kökü + snapshot/rollback), `unc <cmd>` (ek onay). Mutlak yol ve `..` reddedilir; en fazla 8 adım.
5. **Yasaklar:** Ağ, ML, bulut veya kendi kendine öğrenme iddiası taşıyan skill/komut ekleme.
