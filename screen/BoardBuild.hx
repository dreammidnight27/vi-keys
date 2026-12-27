import haxe.macro.Context;
import haxe.macro.Expr;

/** Gives the movie's root (Haxe's boot clip) the functions the mod calls. */
class BoardBuild {
	public static macro function rootFields():Array<Field> {
		var fields = Context.getBuildFields();
		for (name in ["kb_set", "kb_pointer", "kb_show", "kb_fit", "kb_theme"])
			fields.push({name: name, access: [APublic], kind: FVar(macro :Dynamic), pos: Context.currentPos()});
		return fields;
	}
}
