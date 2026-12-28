import json, sys, base64, subprocess
P = """Sprite sheet for 2D game animation, wide 16:9 image. An 8-frame WALK CYCLE of the SAME single character, strict side view, walking toward the right, arranged in a tidy grid of 4 columns and 2 rows, read left to right, top row then bottom row. Every frame shows the full body from head to boots at exactly the same scale, each figure centered in its own equal-sized cell with clear empty space between figures, feet level within each row, no figure overlapping another.

The eight frames in order: (1) contact - right leg forward heel striking, left leg back, left arm forward; (2) down - weight sinking onto the right leg, body lowest; (3) passing - left leg passing under the body, arms near the sides; (4) up - pushing off, body highest, left knee lifting forward; (5) contact - left leg forward heel striking, right leg back, right arm forward; (6) down - weight sinking onto the left leg; (7) passing - right leg passing under the body; (8) up - pushing off, right knee lifting forward. Natural relaxed walk, arms swinging opposite to the legs, slight bob of the head and of the hair.

Identical face, hair, build, clothing and colors in every frame. Style: hand-drawn cel animation character in a warm hand-painted Japanese animated-film style, clean confident dark-brown outlines, flat cel colors with one soft shadow tone, round soft features, natural believable adult proportions.

Background: one completely flat, uniform, solid pure green (#00FF00) chroma-key color filling the whole image. No ground line, no cast shadows, no gradients, no grid lines, no frame borders, no text, no numbers, no labels.

Outfit (LED video wall technician): practical black work t-shirt, black cargo work trousers, scuffed black work boots, brown leather tool pouch on the belt, grey work gloves. No lanyard.

Character: %s"""
name, desc = sys.argv[1], sys.argv[2]
req = {'model': 'gemini-3-pro-image-preview', 'prompt': P % desc, 'n': 1, 'response_format': 'b64_json'}
json.dump(req, open('gem/spritereq_%s.json' % name, 'w'))
r = subprocess.run(['curl', '-sS', '-m', '400', '-o', 'gem/spriteresp_%s.json' % name, '-w', '%{http_code}', '-H', 'Content-Type: application/json', '-d', '@gem/spritereq_%s.json' % name, 'https://generativelanguage.googleapis.com/v1beta/openai/images/generations'], capture_output=True, text=True)
print(name, r.stdout, r.stderr[:200])
d = json.load(open('gem/spriteresp_%s.json' % name))
if 'data' in d:
    b = base64.b64decode(d['data'][0]['b64_json'])
    open('sprites/%s-raw.jpg' % name, 'wb').write(b); print('saved', len(b))
else:
    print(json.dumps(d)[:500])
