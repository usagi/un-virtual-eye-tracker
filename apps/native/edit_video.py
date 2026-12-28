"""Render captions for edit_tests::edit_sequence. One argument, ffmpeg path."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import subprocess
import sys

root = Path('target/review/output/p24/actions')
stages = [
    (0, 15, 'ドライビングを選択'),
    *((i, 2, 'スライダーで感度を 100% から 130% へ') for i in range(1, 22)),
    (22, 21, '右矢印で 1% 微調整　→　131%'),
    (23, 16, '白夜に切り替え　調整中の値を維持'),
    (24, 16, '英語に切り替え'),
    (25, 18, '保存　感度 131%・白夜・英語'),
    (26, 18, '標準値を試す　感度 100%'),
    (27, 18, '変更を取り消す　保存した 131% に復帰'),
    (28, 18, '設定ファイルから再読込　131%・白夜・英語'),
    (29, 18, '月蝕をプレビュー'),
    (30, 16, '取り消すと白夜に復帰'),
]
font = ImageFont.truetype('meiryob.ttc', 23)
with subprocess.Popen([sys.argv[1], '-loglevel','error','-y','-f','rawvideo','-pix_fmt','rgb24',
        '-s','1000x714','-r','15','-i','-','-an','-c:v','libx264','-threads','2',
        '-preset','fast','-crf','14','-pix_fmt','yuv420p','-movflags','+faststart',
        str(root/'controls.mp4')], stdin=subprocess.PIPE) as p:
    for i, count, text in stages:
        im = Image.new('RGB',(1000,714),'#090f1c')
        im.paste(Image.open(root/f'n{i:03}.png'),(0,74))
        draw = ImageDraw.Draw(im)
        draw.text((24,20),text,font=font,fill='#fff6e7')
        draw.text((974,20),'UNVET   /   P2.4',font=font,fill='#76eed6',anchor='ra')
        pixels = im.tobytes()
        for _ in range(count):
            p.stdin.write(pixels)
    p.stdin.close()
    if p.wait():
        raise RuntimeError('ffmpeg failed')
