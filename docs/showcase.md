# Showcase

Every image is real program output, generated offline with no network and no keys. Test data is invented and keeps the real upstream layout.

```sh
docs/showcase/make-screenshots.sh           # both stages
docs/showcase/make-screenshots.sh --text    # run the commands (needs cargo)
docs/showcase/make-screenshots.sh --render  # SVG and PNG (needs rsvg-convert, from librsvg)
```

## Transfers counted from an invented transaction page

```sh
cargo run -q --example showcase
```

![Transfers counted from an invented transaction page](showcase/showcase.png)
