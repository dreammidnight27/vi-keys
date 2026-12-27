// The keyboard screen. The mod sends the whole screen as a list of boxes (`kb_set`) whenever
// something changes; this movie draws them and eases every colour, size and fade by itself.
// Build: ./build.sh (needs Haxe 4).

import flash.display.Shape;
import flash.display.Sprite;
import flash.events.Event;
import flash.text.Font;
import flash.text.TextField;
import flash.text.TextFormat;
import flash.text.TextFormatAlign;

@:font("BarlowSemiCondensed-Medium.ttf", "\u0020-\u007E")
class FontMedium extends Font {}

@:font("BarlowSemiCondensed-Bold.ttf", "\u0020-\u007E")
class FontBold extends Font {}

/** One box: a key, a button, a panel, a line of text or a gauge. */
class Box extends Sprite {
	public static inline var USED = 1;
	public static inline var FOCUS = 2;
	public static inline var PICKED = 4;
	public static inline var CLASH = 8;
	/** Another mod has a hotkey there. */
	public static inline var THEIRS = 16;


	/** The theme: panel, row, key, used key, text, dim text, picked, its ink, used key's ink, edges, slider track, warning, warning text. */
	public static var C = [0x0A0A0B, 0x151618, 0x242528, 0x595C62, 0xF2F2F3, 0xA3A6AC, 0xF2F2F3, 0x111113, 0xFFFFFF, 0x2B2D31, 0x303236, 0xFF4D5E, 0xFF9DAB];

	public var gone = false;

	var kind:String;
	var bg = new Shape();
	var top:TextField;
	var low:TextField;
	var w = 0.0;
	var h = 0.0;
	var state = 0;
	var fill = 0.0;
	var labelText:String = null;
	var lowText:String = null;
	var delay:Int;
	var shown = 0.0;
	/** 1 when just picked, then back to 0: the key dips and springs back. */
	var press = 0.0;
	// Current and wanted: fill r g b, text r g b, focus, outline, gauge, dot.
	var now:Array<Float> = null;
	var want:Array<Float> = [];

	public function new(kind:String, delay:Int) {
		super();
		this.kind = kind;
		this.delay = delay;
		alpha = 0;
		addChild(bg);
		top = field();
		low = field();
	}

	function field():TextField {
		var t = new TextField();
		t.embedFonts = true;
		t.selectable = false;
		addChild(t);
		return t;
	}

	public function set(x:Float, y:Float, w:Float, h:Float, state:Int, label:String, sub:String) {
		this.x = x + w / 2;
		this.y = y + h / 2;
		var same = w == this.w && h == this.h && label == labelText && sub == lowText;
		this.w = w;
		this.h = h;
		if (now != null && state & PICKED != 0 && this.state & PICKED == 0) press = 1;
		this.state = state;
		if (kind == "gauge") fill = Std.parseFloat(sub);
		if (kind == "theme") fill = state & USED != 0 ? 1 : 0;
		if (!same) {
			labelText = label;
			lowText = sub;
			texts();
		}
		aim();
		// New text starts white: colour it, even when the colours didn't change.
		if (!same) draw();
	}

	function line(t:TextField, s:String, bold:Bool, size:Int, align:TextFormatAlign, x:Float, y:Float, w:Float) {
		t.visible = s != "";
		if (s == "") return;
		var f = bold ? Board.bold : Board.medium;
		// Long words shrink to fit.
		while (true) {
			t.defaultTextFormat = new TextFormat(f, size, 0xFFFFFF, null, null, null, null, null, align);
			t.width = 2000;
			t.text = s;
			if (t.textWidth + 5 <= w || size <= 11) break;
			size--;
		}
		t.width = w;
		t.height = size * 1.7;
		t.x = x - this.w / 2;
		t.y = y - this.h / 2;
	}

	function texts() {
		var L = TextFormatAlign.LEFT, C = TextFormatAlign.CENTER, R = TextFormatAlign.RIGHT;
		switch (kind) {
			case "key":
				line(top, labelText, true, 18, L, 5, 3, w - 8);
				line(low, lowText, false, 14, L, 5, h - 25, w - 8);
			case "button":
				line(top, labelText, true, 21, C, 4, h / 2 - 16, w - 8);
				low.visible = false;
			case "choice":
				line(low, lowText, false, 17, R, w - 100, h / 2 - 13, 90);
				line(top, labelText, true, 19, L, 12, h / 2 - 15, w - 112);
			case "theme":
				line(top, labelText, true, 19, L, 14, h - 40, w - 28);
				low.visible = false;
			case "title":
				line(top, labelText, true, Std.int(h * 0.72), L, 0, 0, w);
				low.visible = false;
			case "text", "note":
				low.visible = false;
				top.defaultTextFormat = new TextFormat(Board.medium, 21, 0xFFFFFF);
				top.wordWrap = top.multiline = true;
				top.width = w;
				top.height = h;
				top.text = labelText;
				top.x = -w / 2;
				top.y = -h / 2;
			default:
				top.visible = low.visible = false;
		}
	}

	function aim() {
		var picked = state & PICKED != 0, used = state & USED != 0;
		var f = picked ? C[6] : used ? C[3] : C[2];
		var t = picked ? C[7] : used ? C[8] : kind == "key" ? C[5] : C[4];
		if (kind == "text") t = C[5];
		if (kind == "note") t = C[12];
		if (kind == "panel") f = C[0];
		if (kind == "row") f = C[1];
		want = [
			(f >> 16) & 255, (f >> 8) & 255, f & 255, (t >> 16) & 255, (t >> 8) & 255, t & 255,
			state & FOCUS != 0 ? 1 : 0, state & CLASH != 0 ? 1 : 0, fill,
			state & THEIRS != 0 ? 1 : 0
		];
		if (now == null) {
			now = want.copy();
			draw();
		}
	}

	/** The theme changed. */
	public function recolour() {
		aim();
		draw();
	}

	static function rgb(a:Array<Float>, i:Int):Int {
		return (Std.int(a[i]) << 16) | (Std.int(a[i + 1]) << 8) | Std.int(a[i + 2]);
	}

	function draw() {
		var g = bg.graphics;
		g.clear();
		var l = -w / 2, t = -h / 2;
		var c = rgb(now, 0), ink = rgb(now, 3);
		switch (kind) {
			case "key", "button", "choice":
				if (now[7] > 0.02) {
					g.beginFill(C[11], now[7]);
					// Stays visible around the highlight.
					var o = 3 + 3 * now[6];
					g.drawRoundRect(l - o, t - o, w + 2 * o, h + 2 * o, 14 + 2 * o, 14 + 2 * o);
					g.endFill();
				}
				if (now[6] > 0.02) {
					g.beginFill(C[4], now[6]);
					g.drawRoundRect(l - 3, t - 3, w + 6, h + 6, 20, 20);
					g.endFill();
				}
				// A darker edge under the face makes it a keycap.
				g.beginFill((Std.int(now[0] * 0.72) << 16) | (Std.int(now[1] * 0.72) << 8) | Std.int(now[2] * 0.72));
				g.drawRoundRect(l, t, w, h, 14, 14);
				g.endFill();
				g.beginFill(c);
				g.drawRoundRect(l, t, w, h - 4, 14, 14);
				g.endFill();
				top.textColor = low.textColor = ink;
				// The font has no arrows: draw them.
				var way = ["\u2191", "\u2192", "\u2193", "\u2190"].indexOf(labelText);
				if (way >= 0) {
					top.visible = false;
					g.beginFill(ink);
					for (i in 0...4) {
						var a = (way + [0.0, 1.36, 2.64, 0.0][i]) * Math.PI / 2;
						var x = l + 15 + Math.sin(a) * 8, y = t + 16 - Math.cos(a) * 8;
						if (i == 0) g.moveTo(x, y) else g.lineTo(x, y);
					}
					g.endFill();
				}
				if (now[9] > 0.02) {
					// A dot on its corner, with an edge around it.
					g.beginFill(C[0]);
					g.drawCircle(l + w - 4, t + 4, 8 * now[9]);
					g.endFill();
					g.beginFill(C[6]);
					g.drawCircle(l + w - 4, t + 4, 5.5 * now[9]);
					g.endFill();
				}
				scaleX = scaleY = 1 + (now[6] * 0.05 - press * 0.12) * Math.min(1, 60 / w);
			case "panel", "row":
				g.lineStyle(1, C[9]);
				g.beginFill(c, kind == "panel" ? 0.95 : 1);
				g.drawRoundRect(l, t, w, h, 28, 28);
				g.endFill();
			case "theme":
				// A small keyboard in the theme's own colours: panel, key, used key, picked, text, edge.
				var o = [for (p in lowText.split(",")) Std.parseInt("0x" + p)];
				var out = Math.max(now[6] * 3, now[8] * 5);
				if (out > 0.1) {
					g.beginFill(now[8] > 0.5 ? C[6] : C[4]);
					g.drawRoundRect(l - out, t - out, w + 2 * out, h + 2 * out, 24 + out, 24 + out);
					g.endFill();
				}
				g.beginFill(o[5]);
				g.drawRoundRect(l, t, w, h, 24, 24);
				g.endFill();
				g.beginFill(o[0]);
				g.drawRoundRect(l + 1, t + 1, w - 2, h - 2, 22, 22);
				g.endFill();
				for (i in 0...10) {
					g.beginFill(i == 6 ? o[3] : i % 3 == 1 ? o[2] : o[1]);
					g.drawRoundRect(l + 16 + (i % 5) * 42, t + 18 + Std.int(i / 5) * 42, 36, 36, 10, 10);
					g.endFill();
				}
				top.textColor = o[4];
			case "mouse":
				g.lineStyle(1, C[9]);
				g.beginFill(C[1]);
				g.drawRoundRect(l, t, w, h, 90, 90);
				g.endFill();
			case "gauge":
				// A bar with a knob, in the middle of a taller box that is easy to click.
				var r = 7.0, at = r + (w - 2 * r) * now[8];
				g.beginFill(C[10]);
				g.drawRoundRect(l, -r, w, 2 * r, 2 * r, 2 * r);
				g.endFill();
				g.beginFill(C[6]);
				g.drawRoundRect(l, -r, at + r, 2 * r, 2 * r, 2 * r);
				g.endFill();
				g.beginFill(C[6]);
				g.drawCircle(l + at, 0, 12 + 3 * now[6]);
				g.endFill();
			default:
				top.textColor = kind == "title" ? C[4] : ink;
		}
	}

	/** One frame. Returns false once it has faded out. */
	public function step():Bool {
		if (delay > 0) {
			delay--;
			return true;
		}
		var to = gone ? 0.0 : 1.0;
		if (shown != to) {
			shown += (to - shown) * (gone ? 0.45 : 0.25);
			if (Math.abs(to - shown) < 0.02) shown = to;
			alpha = shown;
		}
		if (gone && shown == 0) return false;
		var moved = false;
		for (i in 0...want.length) {
			var d = want[i] - now[i];
			if (d == 0) continue;
			now[i] = Math.abs(d) < (i < 6 ? 1.5 : 0.01) ? want[i] : now[i] + d * 0.3;
			moved = true;
		}
		if (press > 0) {
			press = press < 0.03 ? 0 : press * 0.78;
			moved = true;
		}
		if (moved) draw();
		return true;
	}
}

class Board extends Sprite {
	public static var medium:String;
	public static var bold:String;

	var boxes = new Map<String, Box>();
	var layer = new Sprite();
	var pointer = new Shape();
	var shade = new Shape();
	var px = 960.0;
	var py = 540.0;
	var open = false;
	var fresh = true;

	public function new() {
		super();
		Font.registerFont(FontMedium);
		Font.registerFont(FontBold);
		medium = new FontMedium().fontName;
		bold = new FontBold().fontName;
		kb_fit(1920, 1080);
		addChild(shade);
		addChild(layer);
		var g = pointer.graphics;
		g.lineStyle(2, 0x0A0A0B);
		g.beginFill(0xFFFFFF);
		g.moveTo(0, 0);
		for (p in [[0, 26], [6, 20], [11, 31], [16, 29], [11, 18], [19, 18], [0, 0]]) g.lineTo(p[0], p[1]);
		g.endFill();
		addChild(pointer);
		alpha = 0;
		visible = false;
		addEventListener(Event.ENTER_FRAME, frame);
	}

	/** One box per line: `id \t kind \t x \t y \t w \t h \t state \t label \t sub`. */
	@:keep public function kb_set(spec:String):Bool {
		var keep = new Map<String, Bool>();
		var order:Array<Box> = [];
		var grew = false;
		for (l in spec.split("\n")) {
			var f = l.split("\t");
			if (f.length < 9) continue;
			// A box of another kind under the same name is another box.
			var id = f[0] + ":" + f[1];
			keep.set(id, true);
			var x = Std.parseFloat(f[2]), y = Std.parseFloat(f[3]);
			var b = boxes.get(id);
			if (b == null) {
				b = new Box(f[1], fresh ? Std.int(x / 130 + y / 180) : 0);
				boxes.set(id, b);
				grew = true;
			}
			b.gone = false;
			b.set(x, y, Std.parseFloat(f[4]), Std.parseFloat(f[5]), Std.parseInt(f[6]), f[7], f[8]);
			order.push(b);
		}
		// The list's order is the drawing order; adding a box again moves it to the top.
		if (grew) for (b in order) layer.addChild(b);
		for (id in boxes.keys()) if (!keep.exists(id)) boxes.get(id).gone = true;
		fresh = false;
		return true;
	}

	@:keep public function kb_pointer(x:Float, y:Float, on:Bool):Bool {
		px = x;
		py = y;
		pointer.visible = on;
		return true;
	}

	/** The size of the game's UI (3840x2160, 3440x1440, ...): the 1920x1080 layout is fitted in its middle. */
	@:keep public function kb_fit(w:Float, h:Float):Bool {
		var s = Math.min(w / 1920, h / 1080);
		scaleX = scaleY = s;
		x = (w - 1920 * s) / 2;
		y = (h - 1080 * s) / 2;
		shade.graphics.clear();
		shade.graphics.beginFill(0x000000, 0.6);
		shade.graphics.drawRect(-x / s, -y / s, w / s, h / s);
		shade.graphics.endFill();
		return true;
	}

	/** The theme's 13 colours (see `Box.C`) as hex, with commas. */
	@:keep public function kb_theme(colours:String):Bool {
		var c = [for (p in colours.split(",")) Std.parseInt("0x" + p)];
		if (c.length != Box.C.length) return false;
		Box.C = c;
		for (b in boxes) b.recolour();
		return true;
	}

	@:keep public function kb_show(on:Bool):Bool {
		if (on && !open) {
			// Start clean, so the keys come in one after another each time.
			for (id in [for (k in boxes.keys()) k]) {
				layer.removeChild(boxes.get(id));
				boxes.remove(id);
			}
			fresh = true;
			pointer.x = px;
			pointer.y = py;
		}
		open = on;
		return true;
	}

	function frame(_) {
		var to = open ? 1.0 : 0.0;
		if (alpha != to) alpha = Math.abs(to - alpha) < 0.03 ? to : alpha + (to - alpha) * 0.3;
		visible = alpha > 0;
		if (!visible) return;
		pointer.x += (px - pointer.x) * 0.55;
		pointer.y += (py - pointer.y) * 0.55;
		for (id in [for (k in boxes.keys()) k]) {
			var b = boxes.get(id);
			if (!b.step()) {
				layer.removeChild(b);
				boxes.remove(id);
			}
		}
	}

	static function main() {
		var b = new Board();
		var root:Dynamic = flash.Lib.current;
		root.addChild(b);
		root.kb_set = b.kb_set;
		root.kb_pointer = b.kb_pointer;
		root.kb_show = b.kb_show;
		root.kb_fit = b.kb_fit;
		root.kb_theme = b.kb_theme;
		#if preview
		// `views.txt`: screens separated by a line "=", each shown for two seconds. A line "@" has the pointer.
		var views = haxe.Resource.getString("views").split("\n=\n");
		var n = 0;
		function view(v:String) {
			for (l in v.split("\n")) if (l.charAt(0) == "@") {
				var p = l.split("\t");
				b.kb_pointer(Std.parseFloat(p[1]), Std.parseFloat(p[2]), true);
			}
			for (l in v.split("\n")) if (l.charAt(0) == "#") b.kb_theme(l.split("\t")[1]);
			b.kb_set(v);
		}
		var fit = haxe.Resource.getString("fit");
		if (fit != null) b.kb_fit(Std.parseFloat(fit.split("x")[0]), Std.parseFloat(fit.split("x")[1]));
		b.kb_pointer(960, 420, true);
		b.kb_show(true);
		view(views[0]);
		flash.Lib.current.addEventListener(Event.ENTER_FRAME, function(_) {
			n++;
			if (n % 120 == 0 && Std.int(n / 120) < views.length) view(views[Std.int(n / 120)]);
		});
		#end
	}
}
