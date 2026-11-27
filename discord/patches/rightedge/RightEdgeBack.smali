.class public final Lcom/discord/nativeapp/RightEdgeBack;
.super Ljava/lang/Object;
.source "SourceFile"


# static fields
.field private static fired:Z

.field private static startX:F

.field private static startY:F

.field private static tracking:Z


# direct methods
.method public static a(Landroid/app/Activity;Landroid/view/MotionEvent;)Z
    .locals 8

    invoke-virtual {p1}, Landroid/view/MotionEvent;->getActionMasked()I

    move-result v0

    if-nez v0, :cond_1

    invoke-virtual {p0}, Landroid/app/Activity;->getWindow()Landroid/view/Window;

    move-result-object v1

    invoke-virtual {v1}, Landroid/view/Window;->getDecorView()Landroid/view/View;

    move-result-object v1

    invoke-virtual {v1}, Landroid/view/View;->getWidth()I

    move-result v1

    if-lez v1, :cond_0

    invoke-virtual {p0}, Landroid/app/Activity;->getResources()Landroid/content/res/Resources;

    move-result-object v1

    invoke-virtual {v1}, Landroid/content/res/Resources;->getDisplayMetrics()Landroid/util/DisplayMetrics;

    move-result-object v1

    iget v1, v1, Landroid/util/DisplayMetrics;->widthPixels:I

    :cond_0
    invoke-virtual {p1}, Landroid/view/MotionEvent;->getX()F

    move-result v2

    add-int/lit16 v4, v1, -0xf0

    int-to-float v4, v4

    const/4 v3, 0x0

    sput-boolean v3, Lcom/discord/nativeapp/RightEdgeBack;->tracking:Z

    sput-boolean v3, Lcom/discord/nativeapp/RightEdgeBack;->fired:Z

    cmpl-float v3, v2, v4

    if-gez v3, :cond_1

    const/4 v3, 0x1

    sput-boolean v3, Lcom/discord/nativeapp/RightEdgeBack;->tracking:Z

    sput v2, Lcom/discord/nativeapp/RightEdgeBack;->startX:F

    invoke-virtual {p1}, Landroid/view/MotionEvent;->getY()F

    move-result v2

    sput v2, Lcom/discord/nativeapp/RightEdgeBack;->startY:F

    :cond_1
    sget-boolean v0, Lcom/discord/nativeapp/RightEdgeBack;->tracking:Z

    if-eqz v0, :cond_6

    invoke-virtual {p1}, Landroid/view/MotionEvent;->getActionMasked()I

    move-result v0

    const/4 v1, 0x1

    if-eq v0, v1, :cond_4

    const/4 v1, 0x3

    if-eq v0, v1, :cond_4

    const/4 v1, 0x2

    if-ne v0, v1, :cond_6

    invoke-virtual {p1}, Landroid/view/MotionEvent;->getX()F

    move-result v2

    sget v3, Lcom/discord/nativeapp/RightEdgeBack;->startX:F

    sub-float v4, v3, v2

    const/high16 v5, 0x41a00000    # 20.0f

    cmpl-float v6, v4, v5

    if-lez v6, :cond_6

    invoke-virtual {p1}, Landroid/view/MotionEvent;->getY()F

    move-result v2

    sget v3, Lcom/discord/nativeapp/RightEdgeBack;->startY:F

    sub-float v3, v3, v2

    invoke-static {v3}, Ljava/lang/Math;->abs(F)F

    move-result v3

    const/high16 v5, 0x42f00000    # 120.0f

    cmpl-float v3, v3, v5

    if-ltz v3, :cond_5

    sget-boolean v3, Lcom/discord/nativeapp/RightEdgeBack;->fired:Z

    if-nez v3, :cond_2

    goto :goto_0

    :cond_2
    const/high16 v5, 0x43160000    # 150.0f

    cmpl-float v5, v4, v5

    if-lez v5, :cond_3

    const/4 v3, 0x1

    sput-boolean v3, Lcom/discord/nativeapp/RightEdgeBack;->fired:Z

    invoke-static {p0}, Lcom/discord/nativeapp/RightEdgeBack;->b(Landroid/app/Activity;)Z

    move-result v3

    if-nez v3, :cond_3

    invoke-virtual {p0}, Landroid/app/Activity;->onBackPressed()V

    :cond_3
    :goto_0
    const/4 v0, 0x1

    return v0

    :cond_4
    const/4 v0, 0x0

    sput-boolean v0, Lcom/discord/nativeapp/RightEdgeBack;->tracking:Z

    sput-boolean v0, Lcom/discord/nativeapp/RightEdgeBack;->fired:Z

    return v0

    :cond_5
    const/4 v0, 0x0

    sput-boolean v0, Lcom/discord/nativeapp/RightEdgeBack;->tracking:Z

    return v0

    :cond_6
    const/4 v0, 0x0

    return v0
.end method

.method public static b(Landroid/app/Activity;)Z
    .locals 5

    invoke-virtual {p0}, Landroid/app/Activity;->getWindow()Landroid/view/Window;

    move-result-object v0

    invoke-virtual {v0}, Landroid/view/Window;->getDecorView()Landroid/view/View;

    move-result-object v0

    new-instance v1, Ljava/util/ArrayList;

    invoke-direct {v1}, Ljava/util/ArrayList;-><init>()V

    const-string v2, "Back"

    const/4 v3, 0x2

    invoke-virtual {v0, v1, v2, v3}, Landroid/view/View;->findViewsWithText(Ljava/util/ArrayList;Ljava/lang/CharSequence;I)V

    invoke-static {v1}, Lcom/discord/nativeapp/RightEdgeBack;->c(Ljava/util/ArrayList;)Z

    move-result v4

    if-eqz v4, :cond_0

    const/4 v0, 0x1

    return v0

    :cond_0
    new-instance v1, Ljava/util/ArrayList;

    invoke-direct {v1}, Ljava/util/ArrayList;-><init>()V

    const-string v2, "Navigate up"

    const/4 v3, 0x2

    invoke-virtual {v0, v1, v2, v3}, Landroid/view/View;->findViewsWithText(Ljava/util/ArrayList;Ljava/lang/CharSequence;I)V

    invoke-static {v1}, Lcom/discord/nativeapp/RightEdgeBack;->c(Ljava/util/ArrayList;)Z

    move-result v4

    if-eqz v4, :cond_1

    const/4 v0, 0x1

    return v0

    :cond_1
    const/4 v0, 0x0

    return v0
.end method

.method private static c(Ljava/util/ArrayList;)Z
    .locals 5

    invoke-virtual {p0}, Ljava/util/ArrayList;->size()I

    move-result v0

    const/4 v1, 0x0

    :goto_0
    if-ge v1, v0, :cond_1

    invoke-virtual {p0, v1}, Ljava/util/ArrayList;->get(I)Ljava/lang/Object;

    move-result-object v2

    check-cast v2, Landroid/view/View;

    invoke-virtual {v2}, Landroid/view/View;->isShown()Z

    move-result v3

    if-eqz v3, :cond_0

    invoke-virtual {v2}, Landroid/view/View;->isEnabled()Z

    move-result v3

    if-eqz v3, :cond_0

    invoke-virtual {v2}, Landroid/view/View;->performClick()Z

    const/4 v0, 0x1

    return v0

    :cond_0
    add-int/lit8 v1, v1, 0x1

    goto :goto_0

    :cond_1
    const/4 v0, 0x0

    return v0
.end method
