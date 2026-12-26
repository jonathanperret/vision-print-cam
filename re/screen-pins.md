# Which pin of the screen does what

2026-12-26, on the camera, with a small program in RAM (not kept). The result is in [the reference](../docs/hardware/camera/screen.md#reading-back); this is how it was found.

The stock firmware leaves the screen's pins to the display block, so its code does not say what PE1 and PE4 are. The program took the pins from the block (selector 16 = 0)
and sent commands `34` and `35`, tearing line off and on, by hand, counting the changes of PE3 in 100 ms, 40 ms after each command. Three tries each:

| Pulsed | Held | Changes after `34`, after `35` |
|---|---|---|
| PE1 | PE4 high | 10, 10 |
| PE1 | PE4 low | **0, 10** |
| PE4 | PE1 high | 10, 10 (8 once) |
| PE4 | PE1 low | 10, 10 |

So PE1 is the write line and PE4 the chip select; PC5 to PC12 are data bits 0 to 7 in that order. (With PE4 held high the panel ignores PE1, so PE4 is not the read line.)

Then, for `04`, `09`, `0a`, `45` and `da`, with the panel selected and the data pins made inputs: `ff` with the chip's pull-ups, `00` with its pull-downs. Nothing drives the lines.
The read line may be tied high on the board or be on a pin with no known use. Those pins were not driven, what is on them being unknown.
