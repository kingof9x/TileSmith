// Android's file picker for TileSmith (Open, pictures for patterns and logos, receiving card files). Android hands the
// picked file back only to Java code, so this small helper (a page with no view, added to TileSmith's screen) shows the
// picker, reads the chosen file and passes its name and bytes to the Rust app (android.rs). It is built into the app
// the same way Slint builds its own Java helper (build.rs), so there is still one codebase.
package com.tilesmith;

import android.app.Activity;
import android.app.Fragment;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;

public class TsPick extends Fragment {
    static native void picked(int req, byte[] data, String name);

    public TsPick() {}

    public static void pick(final Activity a, final int req, final String mime) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                TsPick f = new TsPick();
                Bundle b = new Bundle();
                b.putInt("req", req);
                b.putString("mime", mime);
                f.setArguments(b);
                a.getFragmentManager().beginTransaction().add(f, "tspick").commitAllowingStateLoss();
            }
        });
    }

    @Override
    public void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (saved != null) return;
        String mime = getArguments().getString("mime");
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType(mime == null ? "*/*" : mime);
        try {
            startActivityForResult(i, 1);
        } catch (Exception e) {
            done(null, null);
        }
    }

    @Override
    public void onActivityResult(int code, int result, Intent data) {
        byte[] out = null;
        String name = null;
        if (result == Activity.RESULT_OK && data != null && data.getData() != null) {
            Uri u = data.getData();
            try {
                InputStream in = getActivity().getContentResolver().openInputStream(u);
                ByteArrayOutputStream bo = new ByteArrayOutputStream();
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) bo.write(buf, 0, n);
                in.close();
                out = bo.toByteArray();
            } catch (Exception e) {
                out = null;
            }
            try {
                Cursor c = getActivity().getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null);
                if (c != null) {
                    if (c.moveToFirst()) name = c.getString(0);
                    c.close();
                }
            } catch (Exception e) {
                name = null;
            }
            if (name == null) name = u.getLastPathSegment();
        }
        done(out, name);
    }

    void done(byte[] out, String name) {
        picked(getArguments().getInt("req"), out, name);
        getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
    }
}
