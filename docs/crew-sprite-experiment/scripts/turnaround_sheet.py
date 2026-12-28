import json, sys, base64, subprocess
STYLE = """Character turnaround model sheet for 2D animation, wide 16:9 layout. The SAME single character drawn five times in one horizontal row, full body head to boots, evenly spaced, all the same height with feet on one shared ground line: (1) front view, (2) three-quarter front view, (3) side profile view facing right, (4) three-quarter back view, (5) back view. Relaxed neutral standing pose, arms slightly away from the body, hands visible, calm gentle expression. Identical face, hair, build, clothing and colors in every view.

Style: hand-drawn cel animation character design in a warm hand-painted Japanese animated-film style, clean confident dark-brown pencil outlines, flat cel colors with one soft shadow tone, round soft features, expressive detailed eyes, natural believable adult proportions, muted natural gouache palette. Plain flat warm off-white paper background, no scenery, no props on the ground, no cast shadows, no text, no labels, no numbers, no logos, no borders.

Outfit (LED video wall technician): practical lived-in black work t-shirt, black cargo work trousers, scuffed black work boots, brown leather tool pouch on the belt, red lanyard with a plain blank badge, grey work gloves.

Character: %s"""
name, desc = sys.argv[1], sys.argv[2]
req = {'model': 'gemini-3-pro-image-preview', 'prompt': STYLE % desc, 'n': 1, 'response_format': 'b64_json'}
if len(sys.argv) > 3: req['size'] = sys.argv[3]
json.dump(req, open('gem/sheetreq_%s.json' % name, 'w'))
r = subprocess.run(['curl', '-sS', '-m', '400', '-o', 'gem/sheetresp_%s.json' % name, '-w', '%{http_code}', '-H', 'Content-Type: application/json', '-d', '@gem/sheetreq_%s.json' % name, 'https://generativelanguage.googleapis.com/v1beta/openai/images/generations'], capture_output=True, text=True)
print(name, r.stdout, r.stderr[:200])
d = json.load(open('gem/sheetresp_%s.json' % name))
if 'data' in d:
    b = base64.b64decode(d['data'][0]['b64_json'])
    open('sheets/%s.jpg' % name, 'wb').write(b); print('saved', len(b))
else:
    print(json.dumps(d)[:500])
