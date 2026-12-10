package tech.vetorial.vindex;

import android.graphics.Color;
import android.content.Intent;
import android.os.Bundle;
import android.view.View;
import android.view.Window;

import android.webkit.WebView;
import androidx.activity.OnBackPressedCallback;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;

import com.getcapacitor.BridgeActivity;

/** Registra o plugin do Vlop Clean e mantém o app ENTRE as barras do Android (status em cima, navegação embaixo). */
public class MainActivity extends BridgeActivity {
    private static final int FUNDO = Color.parseColor("#070B14");
    static final String PREFERENCIA_VISUAL = "vindex_visual";

    /** Pinta o que aparece atrás das barras de cima e de baixo (o app fica entre elas). */
    static void pintarFundo(android.app.Activity tela, int cor) {
        tela.getWindow().getDecorView().setBackgroundColor(cor);
        View raiz = tela.findViewById(android.R.id.content);
        if (raiz != null) raiz.setBackgroundColor(cor);
    }
    /** Pasta que outro app (o RoyalHub) pediu para abrir; o plugin entrega uma vez e limpa. */
    static volatile String pastaPedida = null;

    private static void lerPedido(Intent i) {
        if (i == null) return;
        Documentos.lerIntent(i);
        String p = i.getStringExtra("vindex_pasta");
        if (p != null && p.startsWith("/")) pastaPedida = p;
        // atalho do ícone do app (segurar o ícone na tela inicial): abre direto nos arquivos
        String atalho = i.getStringExtra("vindex_atalho");
        if ("arquivos".equals(atalho)) pastaPedida = android.os.Environment.getExternalStorageDirectory().getAbsolutePath();
        else if ("downloads".equals(atalho)) pastaPedida = android.os.Environment.getExternalStoragePublicDirectory(android.os.Environment.DIRECTORY_DOWNLOADS).getAbsolutePath();
        // outro app (navegador, etc.) pediu "abrir downloads": abre direto na pasta Download
        if ("android.intent.action.VIEW_DOWNLOADS".equals(i.getAction())) {
            pastaPedida = android.os.Environment.getExternalStoragePublicDirectory(android.os.Environment.DIRECTORY_DOWNLOADS).getAbsolutePath();
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        lerPedido(intent);
    }

    @Override
    public void onCreate(Bundle savedInstanceState) {
        registerPlugin(VindexPlugin.class);
        super.onCreate(savedInstanceState);

        // O Capacitor não trata o "voltar" do aparelho (sai do app). Aqui ele anda no histórico do app (janelas, subpastas, abas)
        // e só sai quando não há mais para onde voltar.
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override
            public void handleOnBackPressed() {
                WebView w = getBridge() == null ? null : getBridge().getWebView();
                if (w != null && w.canGoBack()) { w.goBack(); return; }
                setEnabled(false);
                getOnBackPressedDispatcher().onBackPressed();
            }
        });
        lerPedido(getIntent());

        Window w = getWindow();
        WindowCompat.setDecorFitsSystemWindows(w, false);
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
        WindowInsetsControllerCompat c = WindowCompat.getInsetsController(w, w.getDecorView());
        c.setAppearanceLightStatusBars(false);     // ícones claros sobre o fundo escuro
        c.setAppearanceLightNavigationBars(false);

        final View raiz = findViewById(android.R.id.content);
        // abre já com o fundo do tema escolhido da última vez (sem tema guardado, o de sempre)
        String guardada = getSharedPreferences(PREFERENCIA_VISUAL, MODE_PRIVATE).getString("fundo", null);
        pintarFundo(this, guardada != null && guardada.matches("#[0-9a-fA-F]{6}") ? Color.parseColor(guardada) : FUNDO);
        // Barras de cima e de baixo (e o teclado) viram margem: nada fica escondido atrás delas, em qualquer versão do Android.
        ViewCompat.setOnApplyWindowInsetsListener(raiz, (v, insets) -> {
            Insets barras = insets.getInsets(WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            Insets teclado = insets.getInsets(WindowInsetsCompat.Type.ime());
            v.setPadding(barras.left, barras.top, barras.right, Math.max(barras.bottom, teclado.bottom));
            return WindowInsetsCompat.CONSUMED;
        });
        ViewCompat.requestApplyInsets(raiz);
    }
}
