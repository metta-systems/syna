The fixture is a subset of Ubuntu's Noto Color Emoji 2.051
(`fonts-noto-color-emoji` 2.051-1build1). The font is distributed under
the [SIL Open Font License 1.1](LICENSE-Noto.txt). Source is
[Google Noto Emoji](https://github.com/googlefonts/noto-emoji).

To regenerate with HarfBuzz, use the default subset flags and retain
the Unicode set in the following string, including both variation selectors.

```sh
hb-subset /usr/share/fonts/truetype/noto/NotoColorEmoji.ttf --text='❤︎❤️😀👍🏽👩‍💻🇺🇦1️⃣🚀🎉🌍🦀😊' --output-file=noto-emoji-subset.ttf
```
