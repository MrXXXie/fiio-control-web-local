from pathlib import Path
import math, struct, zlib
W,H=800,300
def generate(file,variant):
    # Generic original front-panel schematic, not a photograph or traced OEM graphic.
    canvas=bytearray(W*H*4)
    def pixel(x,y,color):
        if 0<=x<W and 0<=y<H: canvas[4*(y*W+x):4*(y*W+x)+4]=bytes(color)
    def rounded(x0,y0,x1,y1,r,c):
        for y in range(y0,y1):
            for x in range(x0,x1):
                nx=max(x0+r,min(x,x1-r-1)); ny=max(y0+r,min(y,y1-r-1))
                if (x-nx)**2+(y-ny)**2<=r*r: pixel(x,y,c)
    def circle(cx,cy,r,c):
        for y in range(cy-r,cy+r+1):
            for x in range(cx-r,cx+r+1):
                if (x-cx)**2+(y-cy)**2<=r*r: pixel(x,y,c)
    rounded(35,48,765,254,19,(12,15,20,120))
    shell=(110,115,127,255) if variant else (55,63,76,255)
    rounded(38,40,762,244,15,shell)
    rounded(48,50,752,234,12,(27,33,43,255))
    rounded(88,76,420,208,10,(8,15,24,255))
    rounded(105,92,400,107,3,(43,108,129,255))
    for i in range(9): rounded(108+i*30,144-((i*17)%45),127+i*30,185,2,(31,132,157,255))
    circle(612,142,70,(81,91,104,255));circle(612,142,63,(44,52,66,255));circle(612,142,49,(62,71,85,255))
    circle(612,95,4,(224,81,104,255))
    for cx in (467,509):circle(cx,189,13,(103,114,127,255));circle(cx,189,8,(8,12,18,255))
    for x in (100,674):rounded(x,245,x+35,253,3,(17,20,25,255))
    def chunk(tag,data):
        return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data)&0xffffffff)
    rows=b''.join(b'\0'+canvas[y*W*4:(y+1)*W*4] for y in range(H))
    png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',W,H,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(rows,9))+chunk(b'IEND',b'')
    file.write_bytes(png)
base=Path(__file__).resolve().parent.parent/'assets'
generate(base/'k17.png',False)
generate(base/'k17_r2r.png',True)
