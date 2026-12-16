package rust.starhive;

import android.app.Activity;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.provider.Settings;
import java.io.File;
import java.io.FileNotFoundException;

// The in-app updater (src/update.rs) downloads the new APK into files/updates, checks
// its SHA-256, then calls install(). Android's own installer reads the file through
// this provider (read-only, only files/updates) and asks the player to confirm.
public class ApkProvider extends ContentProvider {
    static final String AUTHORITY = "io.github.techytj.starhive.apk";
    static final String APK = "application/vnd.android.package-archive";

    // 0: the installer is open, 1: sent to the "install unknown apps" setting first,
    // 2: couldn't open the installer
    public static int install(Activity a, String path) {
        try {
            if (Build.VERSION.SDK_INT >= 26 && !a.getPackageManager().canRequestPackageInstalls()) {
                try {
                    Intent s = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + a.getPackageName()));
                    a.startActivity(s);
                    return 1;
                } catch (Exception e) {
                    // (some TVs have no such page: the installer itself then explains)
                }
            }
            Uri uri = Uri.parse("content://" + AUTHORITY + "/" + new File(path).getName());
            Intent i = new Intent(Intent.ACTION_VIEW);
            i.setDataAndType(uri, APK);
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            a.startActivity(i);
            return 0;
        } catch (Exception e) {
            return 2;
        }
    }

    File file(Uri u) throws FileNotFoundException {
        String name = new File(u.getPath()).getName();
        if (!name.endsWith(".apk")) {
            throw new FileNotFoundException(name);
        }
        return new File(new File(getContext().getFilesDir(), "updates"), name);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri u, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(file(u), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri u) {
        return APK;
    }

    @Override
    public Cursor query(Uri u, String[] proj, String sel, String[] args, String sort) {
        MatrixCursor c = new MatrixCursor(new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE });
        try {
            File f = file(u);
            c.addRow(new Object[] { f.getName(), f.length() });
        } catch (FileNotFoundException e) {
        }
        return c;
    }

    @Override
    public Uri insert(Uri u, ContentValues v) {
        return null;
    }

    @Override
    public int delete(Uri u, String s, String[] a) {
        return 0;
    }

    @Override
    public int update(Uri u, ContentValues v, String s, String[] a) {
        return 0;
    }
}
