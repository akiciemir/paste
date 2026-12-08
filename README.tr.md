<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/paste">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Paste</h3>

  <p align="center">
    Windows için pano geçmişi. Arama, etiketler, favoriler, otomatik kategoriler, şifreli geçmiş, maskelenmiş şifreler.
    <br />
    <a href="#usage"><strong>Belgelere göz at »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/paste/releases/latest">İndir</a>
    &middot;
    <a href="https://github.com/akiciemir/paste/issues/new?labels=bug">Hata Bildir</a>
    &middot;
    <a href="https://github.com/akiciemir/paste/issues/new?labels=enhancement">Özellik İste</a>
    <br />
    <a href="README.md">English</a> | Türkçe
  </p>
</div>

<details>
  <summary>İçindekiler</summary>
  <ol>
    <li><a href="#about-the-project">Proje Hakkında</a><ul><li><a href="#built-with">Kullanılan Teknolojiler</a></li></ul></li>
    <li><a href="#getting-started">Başlarken</a><ul><li><a href="#prerequisites">Gereksinimler</a></li><li><a href="#installation">Kurulum</a></li></ul></li>
    <li><a href="#usage">Kullanım</a></li>
    <li><a href="#roadmap">Yol Haritası</a></li>
    <li><a href="#contributing">Katkı</a></li>
    <li><a href="#license">Lisans</a></li>
    <li><a href="#contact">İletişim</a></li>
    <li><a href="#acknowledgments">Teşekkürler</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## Proje Hakkında

### Özellikler

- Kopyaladıklarınızı saklar: metin (HTML ve RTF biçimiyle birlikte), görsel ve dosyalar (yol olarak).
- Global kısayolla (varsayılan `Ctrl+Shift+V`), tepsi ikonundan ya da Başlat menüsünden imlecin yanında küçük bir pencere açar.
- Bir öğe seçtiğinizde Paste onu önceki pencereye yapıştırır. `Shift+Enter` biçimsiz düz metin yapıştırır. `Ctrl+Enter` sadece kopyalar.
- Yazdıkça arar: içerik, `#etiket` ya da kopyalandığı programın adı.
- Etiketler, favoriler ve her kategori için filtre.
- Otomatik kategoriler: metin, bağlantı, kod, görsel, dosya, yol, e-posta, renk, sayı.
- Seçili öğenin büyük önizlemesi (`Ctrl+P`): metnin tamamı, görsel ya da bütün dosya yolları (silinmiş dosyalar işaretli).
- Her öğenin hangi programdan geldiğini gösterir. Listelediğiniz programlardan gelen kopyalar hiç tutulmaz.
- Menüden ya da tepsiden kaydı duraklatma.
- Geçmiş ve görseller Windows hesabınızla (DPAPI) şifrelenir.
- Şifre yöneticilerinden gelen şifreler maskelenir, sadece bellekte tutulur ve 15 dakika sonra unutulur (bkz. [Gizlilik](#gizlilik)).
- Uygulama içinde ayarlar ekranı (`Ctrl+,`); aynı ayarlar bir JSON dosyasında da durur.
- Aynı şeyi tekrar kopyalamak kopya eklemez, öğeyi en üste taşır. Favoriler öğe sınırıyla ya da "Clear history" ile silinmez.
- Açılış, seçim ve önizleme için kısa animasyonlar.
- Gizli açılış ve Windows ile otomatik başlatma. Tauri ve webview yok.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="built-with"></a>

### Kullanılan Teknolojiler

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="getting-started"></a>

## Başlarken

<a id="prerequisites"></a>

### Gereksinimler

- Windows 10 sürüm 2004 veya üstü ya da Windows 11.
- Rust stable, sadece kaynaktan derlerken.

<a id="installation"></a>

### Kurulum

Son sürümü indirir, otomatik başlatmayı kaydeder ve Paste'i başlatır:

```powershell
irm https://raw.githubusercontent.com/akiciemir/paste/main/install.ps1 | iex
```

Ya da klonlanmış depodan derleyin:

```powershell
.\install.ps1 -FromSource
```

Betik önce çalışan kopyayı kapatır, `paste.exe` dosyasını `%LOCALAPPDATA%\paste` içine kopyalar, Başlat menüsü kısayolunu ve otomatik başlatma kaydını ekler, sonra Paste'i arka planda başlatır. Seçenekler: `-InstallDir <yol>`, özel depo için `-Token <github token>` (ya da `GH_TOKEN`).

0.1'den güncelleme: ilk açılış `history.json` dosyasını ve PNG görselleri şifreli biçime dönüştürür. Eski `config.json` dosyasında olmayan ayarlar varsayılan değerleri alır.

#### Kaldırma

```powershell
.\uninstall.ps1
```

Paste'i kapatır, otomatik başlatma kaydını ve Başlat menüsü kısayolunu kaldırır, `%LOCALAPPDATA%\paste` ve `%USERPROFILE%\.config\aea\.paste` klasörlerini siler. `%USERPROFILE%\.config\aea\.paste` klasörünü (geçmiş, görseller ve config) korumak için `-KeepData` ekleyin.

#### Derleme ve çalıştırma

```powershell
cargo build --release
.\target\release\paste.exe
```

Elle başlatılan Paste penceresini gösterir. `--background` ile başlatılırsa (otomatik başlatmada olduğu gibi) gizli kalır. Aynı anda tek bir Paste çalışır: tekrar başlatmak çalışan kopyayı gösterir.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="usage"></a>

## Kullanım

### Tuşlar

| Tuş | İşlem |
|---|---|
| `Ctrl+Shift+V` | Pencereyi aç veya kapat |
| Yazmak | Arama. `#is`, `is` etiketli öğeleri; `chrome`, Chrome'dan kopyalananları bulur |
| `↑` `↓` `PgUp` `PgDn` | Seçimi taşı |
| `Enter` veya tıklama | Önceki pencereye yapıştır |
| `Shift+Enter` | Düz metin olarak yapıştır |
| `Ctrl+Enter` | Yapıştırmadan kopyala |
| `Ctrl+P` | Önizlemeyi göster veya gizle |
| `Ctrl+D` | Favorilere ekle veya çıkar |
| `Ctrl+T` | Etiketleri düzenle (virgülle ayrılır), `Enter` kaydeder |
| `Ctrl+R` | Maskeli öğeyi göster veya gizle |
| `Shift+Delete` | Öğeyi sil |
| `Ctrl+,` | Ayarlar. `Ctrl+S` kaydeder, `Esc` vazgeçer |
| `Esc` | Önce aramayı temizle, sonra kapat |

Aynı işlemler öğeye sağ tıklayınca da açılır; ayrıca "Never keep copies from <program>" seçeneği vardır. `⋯` menüsü ayarları açar, kaydı duraklatır, önizlemeyi açıp kapatır, config dosyasını ve veri klasörünü açar, geçmişi temizler (favoriler kalır) ve Paste'ten çıkar.

Tepsi ikonuna sol tıklamak Paste'i açar. Sağ tık menüsünde Open, Pause capture, Settings ve Quit vardır.

### Gizlilik

- Geçmiş ve görseller `%USERPROFILE%\.config\aea\.paste` içinde **Windows hesabınızla şifrelenmiş** olarak saklanır (DPAPI, `history.dat` ve `images\*.bin`). Diğer Windows kullanıcıları ve başka bilgisayarlar bunları okuyamaz. Kendi hesabınızda çalışan programlar okuyabilir; yani bu şifreleme başka kişilere ve kopyalanan disklere karşı korur, çalıştırdığınız zararlı yazılıma karşı korumaz.
- `encrypt_history: false` ile geçmiş düz `history.json` ve PNG dosyaları olarak saklanır. Paste bu durumda kırmızı uyarı gösterir. Ayarı değiştirmek mevcut dosyaları dönüştürür.
- KeePass ve KeePassXC dahil birçok şifre yöneticisi kopyaladıkları şifreleri gizli olarak işaretler (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`). Paste bu işaretleri tanır. Bu öğeleri maskeli (`••••••`) gösterir ve **sadece bellekte** tutar, diske hiç yazılmazlar. Son kullanımdan `sensitive_ttl_minutes` dakika sonra (varsayılan 15) ya da Paste kapanınca unutulurlar. Favoriler kapanışa kadar kalır.
- Arama maskeli öğelerin içeriğine bakmaz, sadece etiketlerini ve kaynak programını eşleştirir. Gizli öğelerin biçimi hiç saklanmaz.
- Gizli bir öğe tekrar kopyalandığında gizli işaretleri de birlikte kopyalanır. Böylece Windows pano geçmişi ve diğer araçlar onu yine atlar.
- Bu işaretleri koymayan bir uygulamadan (örneğin düz bir metin dosyasından) kopyalanan şifre, normal metin gibi saklanır. Paste onun şifre olduğunu anlayamaz. Böyle programları `ignore_apps` listesine ekleyin ya da kaydı duraklatın.
- `save_sensitive: true` gizli öğeleri de diske yazar (`encrypt_history` açıksa şifreli). `capture_sensitive: false` gizli öğelerin hiç tutulmamasını sağlar, bellekte bile.
- Kaynak program, panonun sahibidir. Birkaç araç (`clip.exe` gibi) pencere olmadan kopyalar; Paste o zaman öndeki programı kaydeder.
- Paste bu bilgileri ilk açılışta bir kez gösterir.

### Config

Ayarlar uygulama içinden (`Ctrl+,`) ya da ilk açılışta oluşturulan config dosyasından değiştirilebilir:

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
  "sensitive_ttl_minutes": 15,
  "encrypt_history": true,
  "keep_formatting": true,
  "ignore_apps": ["keepass.exe"],
  "tray_icon": true,
  "width": 460,
  "height": 560,
  "background_color": "#16161a",
  "surface_color": "#1f1f25",
  "accent_color": "#3b82f6",
  "text_color": null
}
```

`shortcut`, `Win`, `Ctrl`, `Alt`, `Shift` değiştiricileri ve bir tuş alır, örneğin `Win+Alt+V`. Değiştiricisiz tuş sadece `F1`–`F24` için kabul edilir. Geçersiz kısayol `Ctrl+Shift+V` olur. Kısayol başka bir programdaysa Paste harfler, rakamlar ve `F1`–`F24` için onu klavye kancasıyla yine yakalar. Bazı programlar `Ctrl+Shift+V` kısayolunu "düz metin olarak yapıştır" için kullanır. Paste çalışırken bu kısayol Paste'e gider; ona ihtiyacınız varsa başka bir kısayol seçin. Ayarlar ekranında değiştirilen kısayol hemen geçerli olur.

`max_items` tutulacak öğe sayısıdır, `1` ile `5000` arası. Favoriler bu sayıya dahil değildir. Sınır dolunca önce en eski öğe silinir.

`paste_on_select: false` olursa `Enter` ve tıklama öğeyi sadece kopyalar.

`sensitive_ttl_minutes` `0` ile `10080` arasıdır; `0` gizli öğeleri Paste kapanana kadar tutar. `capture_sensitive`, `save_sensitive` ve `encrypt_history` [Gizlilik](#gizlilik) bölümünde açıklanır.

`keep_formatting: false` sadece düz metni saklar.

`ignore_apps` çalıştırılabilir dosya adlarını listeler, büyük/küçük harf fark etmez. Bu programlarda yapılan kopyalar tutulmaz.

`tray_icon: false` tepsi ikonunu gizler.

`width` ve `height` pencere boyutudur, en az `380` × `360`. `background_color`, `surface_color`, `accent_color` ve `text_color`, `#rgb`, `#rgba`, `#rrggbb` ya da `#rrggbbaa` alır. `text_color: null` tema varsayılanını korur.

Config dosyasındaki değişiklikler yeniden başlatınca, ayarlar ekranındaki değişiklikler hemen geçerli olur.

### Veriler

```text
%USERPROFILE%\.config\aea\.paste\history.dat     (şifresizse history.json)
%USERPROFILE%\.config\aea\.paste\images\         (*.bin, şifresizse *.png)
%USERPROFILE%\.config\aea\.paste\paste.log
```

Geçmiş, metinleri ve biçimlerini, dosya yollarını, etiketleri, favorileri, kaynak programları ve zamanları saklar. `paste.log`, kısayol, pano ve kaydetme hatalarını oluştukça yazar. Okunamayan bir geçmiş dosyası (örneğin başka bir Windows hesabından kopyalanmış) `*.unreadable` olarak yeniden adlandırılır ve Paste boş bir geçmişle başlar. 4 MB'tan büyük metinler, 2 MB'tan büyük biçim verileri ve 40 megapikselden büyük görseller atlanır.

### Otomatik başlatma

Kurulum Paste'i şu anahtara kaydeder:

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

Değer adı: `paste`, komut `"<yol>\paste.exe" --background`. Yönetici izni gerekmez.

### Testler

```powershell
cargo test
```

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="roadmap"></a>

## Yol Haritası

- [x] Metin, görsel ve dosya geçmişi
- [x] Arama, etiketler, favoriler ve otomatik kategoriler
- [x] Şifreli geçmiş ve maskelenmiş şifreler
- [ ] Release .exe'sinde yeni ikonlar

Önerilen özelliklerin (ve bilinen sorunların) tam listesi için [açık issue'lara](https://github.com/akiciemir/paste/issues) bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contributing"></a>

## Katkı

Katkılarınızı bekliyoruz. Önce [CONTRIBUTING.md](CONTRIBUTING.md) dosyasını (İngilizce) okuyun, sonra:

1. Projeyi fork edin
2. Özellik dalınızı açın (`git checkout -b feature/AmazingFeature`)
3. Değişikliklerinizi commit edin (`git commit -m 'feat: add AmazingFeature'`)
4. Dalı push edin (`git push origin feature/AmazingFeature`)
5. Bir Pull Request açın

### En çok katkı verenler:

<a href="https://github.com/akiciemir/paste/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/paste" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="license"></a>

## Lisans

GPL-3.0 lisansıyla dağıtılır. Ayrıntılar için [`LICENSE.md`](LICENSE.md) dosyasına bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contact"></a>

## İletişim

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Proje Bağlantısı: [https://github.com/akiciemir/paste](https://github.com/akiciemir/paste)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="acknowledgments"></a>

## Teşekkürler

* [egui](https://github.com/emilk/egui)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/paste.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/paste/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/paste.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/paste/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/paste.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/paste/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/paste.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/paste/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/paste.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/paste/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
[egui-badge]: https://img.shields.io/badge/egui-1E1E1E?style=for-the-badge&logo=rust&logoColor=white
[egui-url]: https://github.com/emilk/egui
