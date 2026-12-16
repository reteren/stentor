"""Pictures of the installer, drawn from the program's skin: art.py <out folder> <version> [credit]

Every page is one picture of the whole window. The installer puts invisible buttons over the drawn ones and
small pictures over the toggles. Drawn at 1x and 2x: Windows scales by 150 % or more get the 2x pictures,
so the pixels stay sharp. Positions in layout.nsh are at 1x.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
SKIN = ROOT / 'crates/stentor-gpui/assets/skin'
FONT = ROOT / 'crates/stentor-gpui/assets/fonts/Silkscreen-Regular.ttf'
ICON = ROOT / 'crates/stentor-gpui/assets/icons/source.png'

W, H = 560, 440
TEXT, SOFT, OFF, LCD, LED = (0xf3, 0xcf, 0xc0), (0xc0, 0x9a, 0x90), (0x8a, 0x5a, 0x50), (0xff, 0x4a, 0x3a), (0xff, 0x30, 0x30)
# Skin pixels a 9-slice keeps at each side: left, top, right, bottom.
INSETS = {'fx-bay': (11, 11, 11, 11), 'button': (5, 4, 5, 4), 'button-lit': (5, 4, 5, 4), 'lcd-bezel': (4, 3, 4, 3)}

# Places at 1x: x, y, w, h.
WELL = (56, 92, 448, 300)
INSTALL = (200, 312, 160, 40)
FINISH = (200, 312, 160, 40)
LAUNCH = (330, 252, 64, 28)
MUSIC = (444, 48, 32, 28)
CLOSE = (480, 48, 32, 28)
BAR = (100, 232, 360, 28)


def skin(name):
    return Image.open(SKIN / f'{name}.png').convert('RGBA')


def big(im, k):
    """A skin pixel is 2 screen pixels at 1x, nearest neighbour."""
    return im.resize((im.width * 2 * k, im.height * 2 * k), Image.NEAREST)


def tile(canvas, part, box):
    x, y, w, h = box
    for ty in range(y, y + h, part.height):
        for tx in range(x, x + w, part.width):
            piece = part.crop((0, 0, min(part.width, x + w - tx), min(part.height, y + h - ty)))
            canvas.alpha_composite(piece, (tx, ty))


def nine(canvas, name, box, k):
    """A 9-slice: corners kept, edges and middle stretched, all in whole screen pixels."""
    src = skin(name)
    l, t, r, b = INSETS[name]
    s = 2 * k
    x, y, w, h = box
    cols = [(0, l, x, l * s), (l, src.width - r, x + l * s, w - (l + r) * s), (src.width - r, src.width, x + w - r * s, r * s)]
    rows = [(0, t, y, t * s), (t, src.height - b, y + t * s, h - (t + b) * s), (src.height - b, src.height, y + h - b * s, b * s)]
    for sx0, sx1, dx, dw in cols:
        for sy0, sy1, dy, dh in rows:
            if dw > 0 and dh > 0:
                canvas.alpha_composite(src.crop((sx0, sy0, sx1, sy1)).resize((dw, dh), Image.NEAREST), (dx, dy))


def text(canvas, words, size, color, center_x, y, k, spacing=0, left=False):
    draw = ImageDraw.Draw(canvas)
    draw.fontmode = '1'
    font = ImageFont.truetype(str(FONT), size * k)
    widths = [draw.textlength(c, font=font) for c in words]
    width = sum(widths) + spacing * k * (len(words) - 1)
    x = center_x * k if left else center_x * k - width / 2
    for c, cw in zip(words, widths):
        draw.text((round(x), y * k), c, font=font, fill=color)
        x += cw + spacing * k


def label(canvas, words, size, color, box, k, spacing=0):
    """Words centred by their ink in a box: font metrics leave Silkscreen a pixel off both ways."""
    x, y, w, h = scaled(box, k)
    sheet = Image.new('RGBA', (w * 2, h * 2), (0, 0, 0, 0))
    text(sheet, words, size, color, w // k, 0, k, spacing)
    left, top, right, bottom = sheet.getchannel('A').getbbox()
    ink = sheet.crop((left, top, right, bottom))
    canvas.alpha_composite(ink, (x + (w - ink.width) // 2, y + (h - ink.height) // 2))


def scaled(box, k):
    return tuple(v * k for v in box)


def frame(k):
    """The window: plate, blood, the frame with its cut corners, the well, the title buttons."""
    im = Image.new('RGBA', (W * k, H * k), (0, 0, 0, 0))
    tile(im, big(skin('plate-iron'), k), scaled((40, 40, W - 80, H - 80), k))
    im.alpha_composite(skin('blood-1').resize((112 * k, 178 * k), Image.NEAREST), ((W - 22 - 112) * k, 70 * k))
    im.alpha_composite(skin('blood-5').resize((128 * k, 204 * k), Image.NEAREST), (14 * k, (H - 204 - 30) * k))
    tile(im, big(skin('frame-edge-top'), k), scaled((128, 0, W - 256, 40), k))
    tile(im, big(skin('frame-edge-bottom'), k), scaled((128, H - 40, W - 256, 40), k))
    tile(im, big(skin('frame-edge-left'), k), scaled((0, 128, 40, H - 256), k))
    tile(im, big(skin('frame-edge-right'), k), scaled((W - 40, 128, 40, H - 256), k))
    for name, x, y in [('tl', 0, 0), ('tr', W - 128, 0), ('bl', 0, H - 128), ('br', W - 128, H - 128)]:
        im.alpha_composite(big(skin(f'frame-corner-{name}'), k), (x * k, y * k))
    text(im, 'STENTOR SETUP', 16, TEXT, 60, 54, k, spacing=2, left=True)
    nine(im, 'fx-bay', scaled(WELL, k), k)
    im.alpha_composite(title_button(CLOSE_GLYPH, k), (CLOSE[0] * k, CLOSE[1] * k))
    return im


CLOSE_GLYPH = ['X...X', '.X.X.', '..X..', '.X.X.', 'X...X']
NOTE_GLYPH = ['..XXX', '..X.X', '..X.X', 'XXX..', 'XXX..']
NOTE_OFF_GLYPH = ['X.XXX', '.XX.X', '..X.X', 'XXXX.', 'XXX.X']


def title_button(glyph, k, color=TEXT):
    face = skin('title-button').resize((32 * k, 28 * k), Image.NEAREST)
    draw = ImageDraw.Draw(face)
    s = 2 * k
    gx, gy = (32 * k - 5 * s) // 2, (28 * k - 5 * s) // 2
    for row, line in enumerate(glyph):
        for col, c in enumerate(line):
            if c == 'X':
                draw.rectangle((gx + col * s, gy + row * s, gx + col * s + s - 1, gy + row * s + s - 1), fill=color)
    return face


def button(im, box, words, k, lit=False):
    nine(im, 'button-lit' if lit else 'button', scaled(box, k), k)
    # The face sits a skin pixel above the button's bottom shadow.
    x, y, w, h = box
    label(im, words, 16, TEXT, (x, y, w, h - 2), k, spacing=2)


def icon(size):
    return Image.open(ICON).convert('RGBA').resize((size, size), Image.LANCZOS)


def welcome(version, credit, k):
    im = frame(k)
    im.alpha_composite(icon(128 * k), ((W // 2 - 64) * k, 112 * k))
    text(im, 'STENTOR', 24, TEXT, W // 2, 250, k, spacing=4)
    text(im, 'PER-APP VOLUME MIXER', 8, SOFT, W // 2, 282, k, spacing=1)
    text(im, f'VERSION {version}', 8, OFF, W // 2, 296, k, spacing=1)
    button(im, INSTALL, 'INSTALL', k)
    if credit:
        text(im, f'MUSIC: {credit.upper()}', 8, OFF, W // 2, 362, k, spacing=1)
    return im


def installing(k):
    im = frame(k)
    im.alpha_composite(icon(96 * k), ((W // 2 - 48) * k, 116 * k))
    text(im, 'INSTALLING', 16, TEXT, W // 2, 200, k, spacing=2)
    nine(im, 'lcd-bezel', scaled(BAR, k), k)
    return im


def finish(k):
    im = frame(k)
    im.alpha_composite(icon(96 * k), ((W // 2 - 48) * k, 116 * k))
    text(im, 'STENTOR IS READY', 16, TEXT, W // 2, 212, k, spacing=2)
    text(im, 'LAUNCH NOW', 8, SOFT, LAUNCH[0] - 60, LAUNCH[1] + 10, k, spacing=1)
    text(im, 'IT LIVES IN THE TRAY. CTRL+J OPENS IT.', 8, OFF, W // 2, 292, k, spacing=1)
    button(im, FINISH, 'FINISH', k)
    return im


def switch(on, k):
    """The settings' ON/OFF switch, on the plate it covers."""
    x, y, w, h = LAUNCH
    under = finish(k).crop((x * k, y * k, (x + w) * k, (y + h) * k))
    nine(under, 'button-lit' if on else 'button', (0, 0, w * k, h * k), k)
    label(under, 'ON' if on else 'OFF', 16, TEXT if on else OFF, (0, 0, w, h - 2), k, spacing=2)
    return under


def music(on, k):
    """The note button on the frame it covers: its see-through edge shows the frame, not black."""
    x, y, w, h = MUSIC
    under = frame(k).crop((x * k, y * k, (x + w) * k, (y + h) * k))
    under.alpha_composite(title_button(NOTE_GLYPH if on else NOTE_OFF_GLYPH, k, TEXT if on else OFF))
    return under


def bmp(im, path):
    """24-bit BMP for Windows: the see-through corners become black, the window cuts them off anyway."""
    flat = Image.new('RGB', im.size, (0, 0, 0))
    flat.paste(im, mask=im.getchannel('A'))
    flat.save(path)


def main():
    out, version = Path(sys.argv[1]), sys.argv[2]
    credit = sys.argv[3] if len(sys.argv) > 3 else ''
    out.mkdir(parents=True, exist_ok=True)
    for k in (1, 2):
        bmp(welcome(version, credit, k), out / f'welcome{k}.bmp')
        bmp(installing(k), out / f'install{k}.bmp')
        bmp(finish(k), out / f'finish{k}.bmp')
        for on in (True, False):
            state = 'on' if on else 'off'
            bmp(switch(on, k), out / f'launch-{state}{k}.bmp')
            bmp(music(on, k), out / f'music-{state}{k}.bmp')
    places = {'INSTALL': INSTALL, 'FINISH': FINISH, 'LAUNCH': LAUNCH, 'MUSIC': MUSIC, 'CLOSE': CLOSE, 'BAR': BAR, 'WINDOW': (0, 0, W, H)}
    lines = [f'!define {name}_{part} {value}' for name, box in places.items() for part, value in zip('XYWH', box)]
    (out / 'layout.nsh').write_text('\n'.join(lines) + '\n', encoding='ascii')


if __name__ == '__main__':
    main()
