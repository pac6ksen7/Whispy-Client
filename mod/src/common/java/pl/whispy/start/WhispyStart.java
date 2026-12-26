package pl.whispy.start;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class WhispyStart {
    static final Logger LOG = LoggerFactory.getLogger("whispy-start");

    private WhispyStart() {}

    /** Daje launcherowi znać, że gra się wczytała i jego okno może zniknąć. */
    public static void ready() {
        String file = System.getProperty("whispy.ready");
        if (file == null) return;
        try {
            Files.writeString(Path.of(file), "");
        } catch (IOException e) {
            LOG.warn("Nie zapisano znacznika startu: {}", e.toString());
        }
    }
}
