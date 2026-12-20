/* Screen probe for the Vision Print Camera 211646, run from the BootROM loader's on-chip SRAM.
 *
 * A small interpreter: the host (tools/lcdprobe.py) sends a batch of register operations and this runs them and
 * returns. All knowledge of the board (pins, timings, the panel's command table) stays on the host, where it is
 * easy to read and change. The payload only accepts the registers of the screen path (WRITABLE below), never
 * touches the SPI flash, the SD card, the printer, the cameras, memory set-up or clocks, and never disables the
 * watchdog: it reloads it while it waits, and once the host stops talking the BootROM lets it expire, which
 * reboots the camera into its normal firmware.
 *
 * Request block (address in r3): magic, count, done, spare, then count operations of four words {code,a,b,c}.
 * done = number of operations completed; an operation that fails gets bit 31 set in its code and ends the batch.
 *   1 RD    a=spr                    c <- value
 *   2 WR    a=spr b=value
 *   3 UPD   a=spr b=mask c=bits      spr = (spr & ~mask) | bits
 *   4 WAIT  a=spr b=mask c=want      wait until (spr & mask) == want; fails on timeout
 *   5 LCD   a=byte b=1 for data, 0 for command     one byte on the panel bus
 *   6 FILL  a=pixel count b=RGB565   that many pixels of one colour (the address window must be open)
 */
typedef __UINT32_TYPE__ uint32_t; typedef __UINT16_TYPE__ uint16_t; typedef __UINT8_TYPE__ uint8_t;  /* no libc headers needed */
#define MAGIC 0x3150434cu
struct op { uint32_t code,a,b,c; };
struct request { uint32_t magic,count,done,spare; struct op ops[]; };

static inline uint32_t rd(unsigned r){uint32_t v;__asm__ volatile("l.mfspr %0,%1,0":"=&r"(v):"r"(r):"memory");return v;}
static inline void wr(unsigned r,uint32_t v){__asm__ volatile("l.mtspr %0,%1,0"::"r"(r),"r"(v):"memory");}
static void feed(void){if(rd(0x880c))wr(0x880c,0x5001d);}

/* Registers of the screen path, from research/silvergear/display-probe.md and this camera's own firmware. */
static int writable(uint32_t r){
 return r==0x4800||r==0x8840||r==0x8348||r==0x887c||r==0x886c||r==0x8874||
        r==0x8388||r==0x8048||r==0x8108||r==0x8390||r==0x8050||r==0x8110||r==0x8010||
        r==0x88e0||r==0x88ec||
        (r>=0xa800&&r<=0xa86c&&!(r&3))||
        r==0xc800||r==0xc818||r==0xc828||r==0xc830;
}
static int readable(uint32_t r){
 return writable(r)||r==0x880c||r==0x8008||r==0x8088||r==0x80c8||r==0x8090||r==0x80d0||r==0xc80c;
}
static int wait(uint32_t spr,uint32_t mask,uint32_t want){
 for(uint32_t n=0;n<400000u;++n){
  if((rd(spr)&mask)==want)return 0;
  feed();
 }
 return -1;
}
static int lcd_byte(uint32_t value){
 wr(0xa858,value&255u);
 return wait(0xa804,0x80000000u,0x80000000u);
}
static void rs(int data){
 wr(0x8010,(rd(0x8010)&~4u)|(data?4u:0u));
 for(volatile unsigned i=0;i<200;++i){}
}
void probe(struct request *p){
 if(p->magic!=MAGIC)return;
 p->done=0;
 for(uint32_t i=0;i<p->count;++i){
  struct op *o=&p->ops[i];
  int bad=0;
  feed();
  if(o->code==1){ if(readable(o->a))o->c=rd(o->a); else bad=1; }
  else if(o->code==2){ if(writable(o->a))wr(o->a,o->b); else bad=1; }
  else if(o->code==3){ if(writable(o->a)&&!(o->c&~o->b))wr(o->a,(rd(o->a)&~o->b)|o->c); else bad=1; }
  else if(o->code==4){ if(readable(o->a))bad=wait(o->a,o->b,o->c)!=0; else bad=1; }
  else if(o->code==5){ rs(o->b!=0); bad=lcd_byte(o->a)!=0; }
  else if(o->code==6){
   rs(1);
   for(uint32_t n=0;n<o->a&&!bad;++n){
    bad=lcd_byte(o->b>>8)!=0||lcd_byte(o->b)!=0;
    if(bad)o->c=n;
   }
  }
  else bad=1;
  if(bad){ o->code|=0x80000000u; return; }
  p->done=i+1;
 }
}
