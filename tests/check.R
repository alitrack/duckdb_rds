out <- Sys.getenv('RDS_OUTPUT', 'build')
a <- readRDS('tests/lm.rds')
b <- readRDS(file.path(out,'lm.rds'))
z <- data.frame(wt=c(1.7,3.2))
stopifnot(identical(class(a),class(b)), identical(coef(a),coef(b)),
          identical(summary(a)$coefficients,summary(b)$coefficients),
          identical(predict(a,z),predict(b,z)), identical(residuals(a),residuals(b)),
          identical(readRDS('tests/frame.rds'),readRDS(file.path(out,'frame.rds'))))
d <- readRDS(file.path(out,'sql.rds'))
stopifnot(is.data.frame(d), identical(names(d), c('id','x','ok','txt')),
          identical(d$id,c(7L,NA_integer_,0L)), identical(d$x,c(NA_real_,NaN,1.25)),
          identical(d$ok,c(TRUE,FALSE,NA)), identical(d$txt,c('甲',NA_character_,'')),
          identical(readRDS(file.path(out,'seq.rds'))$V1,0:4999),
          identical(readRDS(file.path(out,'zero.rds'))$V1,integer()))
