"""Compose synchronized UNVET review captures. Run from the UNVET workspace root."""
import json
from pathlib import Path
import subprocess
import sys
from PIL import Image, ImageDraw, ImageFont

ffmpeg, folder = sys.argv[1:]
root = Path(folder)
trace = json.loads((root/'trace.json').read_text(encoding="utf-8"))
version="P2.4" if root.name=="p24" or root.parent.name=="p24" else "P2.3"
adjust=folder.endswith("adjust")
assert len(trace)==(72 if adjust else 144)
native=json.loads((root/'native.json').read_text(encoding='utf8')) if adjust else trace
assert len(native)==len(trace)
font = lambda size: ImageFont.truetype("meiryob.ttc", size)
title, sub, small = font(33), font(24), font(18)
mint, white, soft = '#76eed6','#f2f6ff','#b4c2dd'
sections = [(0,"正面","首も目も正面にある状態から開始"),
            (8,"視線だけで計器を確認","目を左下へ動かしても、視点は中央を維持"),
            (30,"右ミラーへ","視線が先に右へ動き、首が追いかける"),
            (47,"右を保持","首を少し戻し、目で画面を見直す"),
            (67,"正面へ復帰","首を正面へ戻すと、視点の保持が解除される"),
            (90,"左ミラーへ","今度は視線補助に頼らず、首を左へ"),
            (108,"左を保持","首と目が逆向きでも視点は左へ"),
            (123,"正面へ復帰","左右の出力がゼロに戻る")]
if adjust:
    sections=[(0,"旋回","首を右へ 35° 振る"),(21,"視点保持","首を 23° まで戻し、右を保持"),
              (36,"感度を変更","首は 23° のまま、感度を 100% から 110% へ"),(56,"正面復帰","首を正面へ戻す")]
with subprocess.Popen([ffmpeg,'-loglevel','error','-y','-f','rawvideo','-pix_fmt','rgb24',
 '-s','2160x1080','-r','12','-i','-','-an','-c:v','libx264','-threads','3',
 '-preset','fast','-crf','15','-pix_fmt','yuv420p','-movflags','+faststart',str(root/f'UNVET-{version}.mp4')],stdin=subprocess.PIPE) as proc:
 for i,s in enumerate(trace):
    im=Image.new('RGB',(2160,1080),'#090f1c')
    pen=ImageDraw.Draw(im)
    _,name,hint=next(r for r in reversed(sections) if r[0]<=i)
    pen.text((42,24),'UNVET    /    '+name,white,font=title)
    pen.text((810,32),hint,soft,font=sub)
    pen.text((2116,36),version+'     /     同一入力の再生     ·     12 fps',soft,font=small,anchor='ra')
    pen.line((42,95,2116,95),'#34425f',2)
    for x,label,color in [(42,'01    現行 Web 版',soft),(1108,'02    UNUIT   /   運転席',mint)]:
        pen.text((x,128),label,color,font=sub)
    web=Image.open(root/f'w{i:03d}.png').convert('RGB').crop((88,7,1352,805))
    im.paste(web.resize((1000,632),Image.Resampling.LANCZOS),(42,192))
    im.paste(Image.open(root/f'n{i:03d}.png').convert('RGB'),(1108,188))
    pen.line((42,864,2116,864),'#34425f',2)
    r=s['blendReading']
    meters=[(42,"首  /  左右","#ffcf77",r['head'][0]),(563,"目  /  左右","#91baff",r['eye'][0]),(1084,"視点  /  左右",mint,s['lookYawNorm']*100)]
    if adjust:
        assert abs(native[i]['blendReading']['head'][0]-r['head'][0])<0.1
        meters=[(42,'首  /  左右','#ffcf77',r['head'][0]),(563,'Web  出力',white,s['lookYawNorm']*100),(1084,'UNUIT  出力',mint,native[i]['lookYawNorm']*100)]
    for x,label,col,v in meters:
        pen.text((x,910),label,col,font=sub)
        pen.text((x+218,898),f"{v if abs(v)>=0.05 else 0:+.1f}"+('%' if x==1084 or (adjust and x==563) else '°'),white,font=title)
    pen.text((2116,911),"合成入力   /   実ゲームへの送信なし",soft,font=sub,anchor='ra')
    pen.rectangle((42,1016,2116,1020),'#26344a')
    pen.rectangle((42,1016,42+int((i+1)*2074/len(trace)),1020),mint)
    if i==(45 if adjust else 56): im.save(root/'side-by-side.png')
    proc.stdin.write(im.tobytes())
 proc.stdin.close()
 if proc.wait()!=0: raise RuntimeError("video encoding failed")
