import json, sys, base64, subprocess, os
CHARS = {
 'f': "an adult woman in her thirties, medium athletic build, hair tied back in a single mid-length ponytail that is visible from every angle, friendly calm face, no hat, no glasses",
 'm': "an adult man in his thirties, medium sturdy build, short neat hair, clean-shaven, friendly calm face, no hat, no glasses",
}
BASE = """Sprite sheet for 2D game animation, wide 16:9 image. {n} frames of the SAME single character arranged in a tidy grid of 4 columns and 2 rows, read left to right, top row then bottom row. Every frame shows the full body from head to boots at exactly the same scale, each figure centered in its own equal-sized cell with clear empty magenta space on all sides, never touching or overlapping another figure, feet at the same level within each row.

{action}

Character: {char}. Identical face, hair, build, clothing and colors in every frame.

Outfit: a sleeveless hi-vis safety vest worn open-necked over a black short-sleeved t-shirt, charcoal grey work trousers, black work boots, dark grey work gloves. The vest has two horizontal light silver-grey reflective bands around the body and one vertical silver-grey band over each shoulder. The back of the vest is completely plain between the bands: no text, no logo, no pockets.

STRICT COLOR CODING (the art will be recolored by software, so these flat colors matter): skin is a flat light tan (#D9A066) with one slightly darker tan shadow tone; ALL hair and eyebrows are a flat pure bright blue (#1E50FF) with one slightly darker blue shadow tone; the vest fabric is a flat bright lime yellow-green (#B6FF00) with one slightly darker lime shadow tone. Nothing else in the image uses tan, blue or lime. No brown leather, no orange, no belt pouch, no lanyard, no badge.

Style: hand-drawn cel animation character in a warm hand-painted Japanese animated-film style, clean confident dark outlines of even weight, flat cel colors with only one soft shadow tone per color, no gradients, no texture, no painterly brushwork on the figure, round soft features, natural believable adult proportions, about 7 heads tall.

Background: one completely flat, uniform, solid pure magenta (#FF00FF) chroma-key color filling the whole image. No ground line, no cast shadows, no gradients, no grid lines, no frame borders, no text, no numbers, no labels, no props, no objects of any kind."""
CARRY = "both elbows bent and both gloved hands held forward at chest height, about shoulder-width apart, palms facing each other, as if gripping the two top corners of an invisible square panel carried in front of the body. Do NOT draw any panel or object: the hands are empty"
STEPS = "The eight frames in order: (1) right foot forward with heel touching down, left foot back; (2) weight settling onto the right foot, left heel lifting; (3) left leg swinging past the right leg, feet close together; (4) left foot reaching forward, right foot pushing off; (5) left foot forward with heel touching down, right foot back; (6) weight settling onto the left foot, right heel lifting; (7) right leg swinging past the left leg, feet close together; (8) right foot reaching forward, left foot pushing off. Small natural relaxed steps, torso upright in every frame, head level, no high knees, no crouching, no leaning, no running."
ACTIONS = {
 'walk_carry': "An 8-frame WALK CYCLE in THREE-QUARTER FRONT VIEW: the character walks toward the right of the image with the body angled about 45 degrees, halfway between facing the viewer and facing right, so the face and the front of the vest are visible. In EVERY frame the arms hold the same carrying pose: " + CARRY + ". Only the legs step. " + STEPS,
 'walk_empty': "An 8-frame WALK CYCLE in THREE-QUARTER FRONT VIEW: the character walks toward the right of the image with the body angled about 45 degrees, halfway between facing the viewer and facing right, so the face and the front of the vest are visible. The hands are empty and relaxed, and the arms swing gently, each arm moving opposite to the leg on the same side. " + STEPS,
 'place': "An 8-frame ACTION SEQUENCE (not a walk): the character stands in one spot with both feet planted flat, lifting an invisible square panel up onto a wall that would be just to the right. Do NOT draw any panel, wall or object: the hands are empty. The eight frames in order: (1) three-quarter front view angled toward the right, " + CARRY + "; (2) turned to a SIDE PROFILE view facing right, same carrying pose; (3) side profile facing right, both hands raised to chin height; (4) side profile, both hands raised to forehead height; (5) side profile, both hands just above the head, elbows bent; (6) side profile, both arms stretched up and forward, hands well above the head, palms pressing forward; (7) the same raised-arms pose leaning very slightly forward; (8) the same raised-arms pose with elbows slightly more bent. Frames 2 to 8 are all strict side profile facing right with feet in the same place.",
 'turn': "An 8-frame TURNAROUND ACTION SEQUENCE (not a walk): the character stands in one spot with both feet planted, lowers the arms and turns around on the spot. The hands are empty. The eight frames in order: (1) SIDE PROFILE facing right, both arms stretched up and forward with hands above the head; (2) side profile facing right, arms lowered to shoulder height, reaching forward; (3) side profile facing right, arms relaxed down at the sides; (4) THREE-QUARTER BACK view, turned away from the viewer and toward the right, arms at the sides; (5) full BACK VIEW, facing directly away from the viewer, the whole plain back of the vest visible, arms at the sides; (6) THREE-QUARTER BACK view, turned away from the viewer and toward the left, arms at the sides; (7) SIDE PROFILE facing LEFT, arms at the sides; (8) full FRONT VIEW facing the viewer, standing neutral, arms relaxed at the sides.",
}
g, act, tag = sys.argv[1], sys.argv[2], sys.argv[3]
prompt = BASE.format(n=8, action=ACTIONS[act], char=CHARS[g]) + os.environ.get('EXTRA', '')
req = {'model': 'gemini-3-pro-image-preview', 'prompt': prompt, 'n': 1, 'response_format': 'b64_json'}
if len(sys.argv) > 4: req.update(json.loads(sys.argv[4]))
name = '%s_%s_%s' % (g, act, tag)
json.dump(req, open('ts/req/%s.json' % name, 'w'))
r = subprocess.run(['curl', '-sS', '-m', '500', '-o', 'ts/req/%s.resp' % name, '-w', '%{http_code}', '-H', 'Content-Type: application/json', '-d', '@ts/req/%s.json' % name, 'https://generativelanguage.googleapis.com/v1beta/openai/images/generations'], capture_output=True, text=True)
d = json.load(open('ts/req/%s.resp' % name))
d = d[0] if isinstance(d, list) else d
if 'data' in d:
    b = base64.b64decode(d['data'][0]['b64_json'])
    open('ts/raw/%s.jpg' % name, 'wb').write(b); print(name, r.stdout, 'saved', len(b)); open('ts/count.txt', 'a').write(name + '\n')
else:
    print(name, r.stdout, json.dumps(d)[:400])
os.remove('ts/req/%s.resp' % name)
