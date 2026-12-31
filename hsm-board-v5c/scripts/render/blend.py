from PIL import Image,ImageChops,ImageFilter
for k,out in(('a','main-clear-screen.png'),('t','main-clear-screen-top.png')):
    a,b=(Image.open(f'g-{k}{i}.png').convert('RGB') for i in(0,1))
    print(k,a.size,ImageChops.difference(a.crop((900,700,1500,1000)),b.crop((900,700,1500,1000))).getextrema())
    Image.blend(a,b,.27).save(out)
