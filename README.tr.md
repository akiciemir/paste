<p align="center"><img src="assets/logo.svg" width="96" alt="Paste"></p>
<h1 align="center">Paste</h1>
<p align="center">Windows için pano geçmişi. Arama, etiketler, favoriler, otomatik kategoriler, maskelenmiş şifreler.</p>
<p align="center"><a href="README.md">English</a> | Türkçe</p>

---

## Özellikler

- Kopyaladıklarınızı saklar: metin, görsel ve dosyalar (yol olarak).
- Global kısayolla (varsayılan `Ctrl+Shift+V`) imlecin yanında küçük bir pencere açar.
- Bir öğe seçtiğinizde Paste onu önceki pencereye yapıştırır. `Ctrl+Enter` sadece kopyalar.
- Yazdıkça arar. `#etiket` etikete göre süzer.
- Etiketler, favoriler ve her kategori için filtre.
- Otomatik kategoriler: metin, bağlantı, kod, görsel, dosya, yol, e-posta, renk, sayı.
- Aynı şeyi tekrar kopyalamak kopya eklemez, öğeyi en üste taşır.
- Şifre yöneticilerinden gelen şifreler maskelenir ve sadece bellekte tutulur (bkz. [Gizlilik](#gizlilik)).
- Favoriler öğe sınırıyla ya da "Clear history" ile silinmez.
- Kısayol, öğe sınırı, yapıştırma davranışı, gizlilik, pencere boyutu ve renkler için JSON config.
- Gizli açılış ve Windows ile otomatik başlatma. Başlat menüsünden, Windows Arama'dan ya da [zest](https://github.com/akiciemir/zest) gibi bir başlatıcıdan açılır.
- Tauri ve webview yok.

## Tuşlar

| Tuş | İşlem |
|---|---|
| `Ctrl+Shift+V` | Pencereyi aç veya kapat |
| Yazmak | Arama. `#is`, `is` etiketli öğeleri bulur |
| `↑` `↓` `PgUp` `PgDn` | Seçimi taşı |
| `Enter` veya tıklama | Önceki pencereye yapıştır |
| `Ctrl+Enter` | Yapıştırmadan kopyala |
| `Ctrl+D` | Favorilere ekle veya çıkar |
| `Ctrl+T` | Etiketleri düzenle (virgülle ayrılır), `Enter` kaydeder |
| `Ctrl+R` | Maskeli öğeyi göster veya gizle |
| `Shift+Delete` | Öğeyi sil |
| `Esc` | Önce aramayı temizle, sonra kapat |

Aynı işlemler öğeye sağ tıklayınca da açılır. `⋯` menüsü config dosyasını ve veri klasörünü açar, geçmişi temizler (favoriler kalır) ve Paste'ten çıkar.

## Gizlilik

> [!WARNING]
> Geçmiş `%USERPROFILE%\.config\aea\.paste` içinde **şifrelenmeden** saklanır. Kullanıcı klasörünüzü okuyabilen herkes onu da okuyabilir.

- KeePass ve KeePassXC dahil birçok şifre yöneticisi kopyaladıkları şifreleri gizli olarak işaretler (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`). Paste bu işaretleri tanır. Bu öğeleri maskeli (`••••••`) gösterir ve **sadece bellekte** tutar. Diske hiç yazılmazlar, Paste kapanınca silinirler.
- Arama maskeli öğelerin içeriğine bakmaz, sadece etiketlerini eşleştirir.
- Gizli bir öğe tekrar kopyalandığında gizli işaretleri de birlikte kopyalanır. Böylece Windows pano geçmişi ve diğer araçlar onu yine atlar.
- Bu işaretleri koymayan bir uygulamadan (örneğin düz bir metin dosyasından) kopyalanan şifre, normal metin gibi saklanır. Paste onun şifre olduğunu anlayamaz.
- `save_sensitive: true` gizli öğeleri de `history.json` dosyasına yazar. Bu dosya şifrelenmez. Ayar açıkken Paste kırmızı bir uyarı gösterir.
- `capture_sensitive: false` gizli öğelerin hiç tutulmamasını sağlar, bellekte bile.
- Paste bu bilgileri ilk açılışta bir kez gösterir.

## Gereksinimler

- Windows 10 sürüm 2004 veya üstü ya da Windows 11.
- Rust stable, sadece kaynaktan derlerken.

## Kurulum

Son sürümü indirir, otomatik başlatmayı kaydeder ve Paste'i başlatır:

```powershell
irm https://raw.githubusercontent.com/akiciemir/paste/main/install.ps1 | iex
```

Ya da klonlanmış depodan derleyin:

```powershell
.\install.ps1 -FromSource
```

Betik önce çalışan kopyayı kapatır, `paste.exe` dosyasını `%LOCALAPPDATA%\paste` içine kopyalar, Başlat menüsü kısayolunu ve otomatik başlatma kaydını ekler, sonra Paste'i arka planda başlatır. Seçenekler: `-InstallDir <yol>`, özel depo için `-Token <github token>` (ya da `GH_TOKEN`).

## Kaldırma

```powershell
.\uninstall.ps1
```

Paste'i kapatır, otomatik başlatma kaydını ve Başlat menüsü kısayolunu kaldırır, `%LOCALAPPDATA%\paste` ve `%USERPROFILE%\.config\aea\.paste` klasörlerini siler. `%USERPROFILE%\.config\aea\.paste` klasörünü (geçmiş, görseller ve config) korumak için `-KeepData` ekleyin.

## Derleme ve çalıştırma

```powershell
cargo build --release
.\target\release\paste.exe
```

Elle başlatılan Paste penceresini gösterir. `--background` ile başlatılırsa (otomatik başlatmada olduğu gibi) gizli kalır. Aynı anda tek bir Paste çalışır: tekrar başlatmak çalışan kopyayı gösterir.

## Config

İlk açılışta oluşturulan config dosyası:

```text
%USERPROFILE%\.config\aea\.paste\config.json
```

Dosya yoksa ya da bozuksa Paste varsayılanları kullanır ve çökmez. Tek bir hatalı değer kendi varsayılanına döner, diğer değerler korunur.

```json
{
  "shortcut": "Ctrl+Shift+V",
  "max_items": 500,
  "paste_on_select": true,
  "capture_sensitive": true,
  "save_sensitive": false,
  "width": 460,
  "height": 560,
  "background_color": "#16161a",
  "surface_color": "#1f1f25",
  "accent_color": "#3b82f6",
  "text_color": null
}
```

`shortcut`, `Win`, `Ctrl`, `Alt`, `Shift` değiştiricileri ve bir tuş alır, örneğin `Win+Alt+V`. Değiştiricisiz tuş sadece `F1`–`F24` için kabul edilir. Geçersiz kısayol `Ctrl+Shift+V` olur. Kısayol başka bir programdaysa Paste harfler, rakamlar ve `F1`–`F24` için onu klavye kancasıyla yine yakalar. Bazı programlar `Ctrl+Shift+V` kısayolunu "düz metin olarak yapıştır" için kullanır. Paste çalışırken bu kısayol Paste'e gider; ona ihtiyacınız varsa başka bir kısayol seçin.

`max_items` tutulacak öğe sayısıdır, `1` ile `5000` arası. Favoriler bu sayıya dahil değildir. Sınır dolunca önce en eski öğe silinir.

`paste_on_select: false` olursa `Enter` ve tıklama öğeyi sadece kopyalar.

`capture_sensitive` ve `save_sensitive` [Gizlilik](#gizlilik) bölümünde açıklanır.

`width` ve `height` pencere boyutudur, en az `380` × `360`. `background_color`, `surface_color`, `accent_color` ve `text_color`, `#rgb`, `#rgba`, `#rrggbb` ya da `#rrggbbaa` alır. `text_color: null` tema varsayılanını korur.

Config dosyasını düzenledikten sonra Paste'i yeniden başlatın.

## Veriler

```text
%USERPROFILE%\.config\aea\.paste\history.json
%USERPROFILE%\.config\aea\.paste\images\
%USERPROFILE%\.config\aea\.paste\paste.log
```

`history.json` metinleri, dosya yollarını, etiketleri, favorileri ve zamanları saklar. Kopyalanan görseller `images\` içinde PNG olarak saklanır. `paste.log`, kısayol, pano ve kaydetme hatalarını oluştukça yazar. 4 MB'tan büyük metinler ve 40 megapikselden büyük görseller atlanır.

## Otomatik başlatma

Kurulum Paste'i şu anahtara kaydeder:

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

Değer adı: `paste`, komut `"<yol>\paste.exe" --background`. Yönetici izni gerekmez.

## Testler

```powershell
cargo test
```

## Katkı

Bkz. [CONTRIBUTING.md](CONTRIBUTING.md).

## Lisans

GPL-3.0. Bkz. [LICENSE.md](LICENSE.md).

## Depo

https://github.com/akiciemir/paste
