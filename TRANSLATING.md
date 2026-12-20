# Translate LocalSquad

You can add a language with one UTF-8 JSON file. No Rust toolchain, server or registration is needed to preview a new language.

## Add a language

1. Copy `locales/en.json` to a new file, for example `locales/it.json`. Use a language tag such as `it`, `pt-BR` or `zh-Hant`. Use a lowercase two- or three-letter language code and hyphens between subtags.
2. Set `_name` to the language name in its own language, such as `Italiano`. Translate the values on the right. Keep the keys on the left unchanged.
3. Save as UTF-8. Use plain text. Keep LocalSquad, IPv4, Noise, WebRTC, DTLS-SRTP and keyboard shortcuts recognizable. Use short button labels and natural wording. Do not translate names, user messages or security codes.
4. Copy just your new file to a directory named `locales` next to `LocalSquad.exe`. For example, put the program in `C:\LocalSquad` and your file at `C:\LocalSquad\locales\it.json`.
5. Close the program, wait about six seconds, then reopen it. Choose your language in the top-right menu on first launch, or open the gear in the lower left and use the first dropdown. Changing languages takes effect immediately.

A small preview file can contain only the following entries.

```json
{
  "_name": "Italiano",
  "settings": "Impostazioni",
  "choose": "Seleziona un contatto",
  "save": "Salva"
}
```

Missing or empty strings use English. A partial dictionary is useful while translating. Complete every key before submitting your translation. The application reads up to 32 additional packs, each at most 64 KiB, from the first 128 directory entries. Each value must be a string no longer than 2048 UTF-8 bytes. The language name is limited to 48 characters. Avoid control characters, comments, duplicate keys and trailing commas.

Built-in language codes are protected from replacement by external files. To preview changes to a built-in translation, use a temporary unused regional variant, for example `de-AT.json` for German, with a distinctive name. Submit changes to the original `de.json` when correcting the shared German translation. Keep translation files from sources you trust.

## Optional helper

The helper needs Python 3.9 or later and uses only the standard library. Run these commands from the project or kit directory. On systems without the Windows Python launcher, use `python3` in place of `py`.

| Task | Command |
| --- | --- |
| Create a blank Italian template without overwriting existing files | `py tools/locales.py new it "Italiano"` |
| Check a translation | `py tools/locales.py check it` |
| Check all translations against English | `py tools/locales.py check` |
| Append missing keys as empty strings, preserving existing work | `py tools/locales.py sync it` |

The English dictionary is the reference. The checker reports unknown keys, missing or blank values, duplicates, invalid JSON and unsupported formatting. It cannot assess grammar or translation quality.

## Language review and GitHub

- Test the welcome screen, language dropdown, narrow window, chat and call controls. Try a bad IPv4 address and check the error message. Date and time formatting follows the chosen language. System dialogs and hardware names may follow the operating system.
- Keep the security warning explicit. Users must compare all five groups through a trusted channel and close the dialog if the codes differ. A delivery receipt indicates delivery to the other computer, not that the recipient read the message.
- Fork the project. Add or edit the JSON file in `locales/`, run the checker and open a pull request with just that file. Mention the language, regional choices and any strings needing review. Do not include an EXE, messages or profile data.
- The build discovers files in `locales/` automatically. Maintainers can run `cargo test --locked` and `cargo build --release --locked`. The output contains every built-in dictionary. A source change for new interface text should update the English reference and all shipped translations.

## Кратко по-русски

Скопируйте `locales/en.json` под новым кодом языка, например `it.json`. В поле `_name` напишите название языка на нём самом. Меняйте значения, сохраняя ключи. Для предпросмотра поместите файл в подпапку `locales` рядом с программой и перезапустите её. Незавершённые строки отображаются на английском.

Для проверки выполните `py tools/locales.py check it`. Чтобы дополнить старый перевод новыми ключами, выполните `py tools/locales.py sync it`. Готовый JSON добавьте в каталог `locales` репозитория и отправьте через pull request. Список языков при сборке обновляется автоматически.
